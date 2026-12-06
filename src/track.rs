//! Tracks: a grid of cells on graph paper. Cars sit on cells; the road is
//! where they may go, everything else is paper (and the odd ink blot).
//!
//! A track is drawn either from a spec (a closed curve through control
//! points, with a width, rasterised) or from text (the editor's format, and
//! the files players drop into the state folder). The finish line is a
//! straight row or column of cells across the road with a direction; a
//! distance field from the line, the long way round, measures progress for
//! the computer drivers and the standings.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub struct P {
    pub x: i32,
    pub y: i32,
}

impl P {
    pub const fn new(x: i32, y: i32) -> P {
        P { x, y }
    }
    pub fn add(self, o: P) -> P {
        P::new(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: P) -> P {
        P::new(self.x - o.x, self.y - o.y)
    }
    /// Chebyshev length: what one move of this size covers on the grid.
    pub fn cheb(self) -> i32 {
        self.x.abs().max(self.y.abs())
    }
}

pub const ROAD: u8 = b'.';
pub const LINE: u8 = b'F';
pub const PAPER: u8 = b' ';
pub const INK: u8 = b'~';
pub const DOODLE: u8 = b'*';

/// The finish line. `vertical`: a column of cells at x = `at`, rows
/// `lo..=hi`, crossed moving along x; else a row at y = `at`. `sign` is the
/// race direction along that axis. The line cells count as past the line.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub vertical: bool,
    pub at: i32,
    pub lo: i32,
    pub hi: i32,
    pub sign: i32,
}

impl Line {
    fn along(&self, x: f32, y: f32) -> (f32, f32) {
        if self.vertical { (x, y) } else { (y, x) }
    }
    fn cell(&self, along: i32, across: i32) -> P {
        if self.vertical { P::new(along, across) } else { P::new(across, along) }
    }
    /// The boundary sits half a cell before the line cells.
    fn boundary(&self) -> f32 {
        self.at as f32 - 0.5 * self.sign as f32
    }
    fn after(&self, along: f32) -> bool {
        (along - self.boundary()) * self.sign as f32 > 0.0
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub cells: Vec<u8>,
    pub line: Line,
    pub laps: u8,
    /// Remaining distance to the line, in king moves; u32::MAX off the road.
    #[serde(skip)]
    pub dist: Vec<u32>,
    #[serde(skip)]
    pub lap_len: u32,
}

impl Track {
    pub fn at(&self, p: P) -> u8 {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            return PAPER;
        }
        self.cells[(p.y * self.w + p.x) as usize]
    }

    pub fn road(&self, p: P) -> bool {
        matches!(self.at(p), ROAD | LINE)
    }

    pub fn dist(&self, p: P) -> u32 {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            return u32::MAX;
        }
        self.dist.get((p.y * self.w + p.x) as usize).copied().unwrap_or(u32::MAX)
    }

    /// Walks the straight path from `a` to `b`. `None` when every cell it
    /// touches is road, else the last road cell before it leaves the road.
    pub fn path_clear(&self, a: P, b: P) -> Option<P> {
        let d = b.sub(a);
        let n = d.cheb() * 4;
        if n == 0 {
            return if self.road(a) { None } else { Some(a) };
        }
        let mut last = a;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let c = P::new((a.x as f32 + d.x as f32 * t).round() as i32, (a.y as f32 + d.y as f32 * t).round() as i32);
            if !self.road(c) {
                return Some(last);
            }
            last = c;
        }
        None
    }

    /// Whether the move from `a` to `b` crosses the finish line: +1
    /// forwards, -1 backwards, with the fraction of the move at the line.
    pub fn crossing(&self, a: P, b: P) -> Option<(i32, f32)> {
        let l = &self.line;
        let (a0, a1) = l.along(a.x as f32, a.y as f32);
        let (b0, b1) = l.along(b.x as f32, b.y as f32);
        let (fa, fb) = (l.after(a0), l.after(b0));
        if fa == fb {
            return None;
        }
        let t = (l.boundary() - a0) / (b0 - a0);
        let across = a1 + (b1 - a1) * t;
        if across < l.lo as f32 - 0.5 || across > l.hi as f32 + 0.5 {
            return None;
        }
        Some((if fb { 1 } else { -1 }, t))
    }

    /// The starting grid, pole first: cells just past the line.
    pub fn grid(&self) -> Vec<P> {
        let l = self.line;
        let span = l.hi - l.lo + 1;
        let (lo, hi) = if span >= 5 { (l.lo + 1, l.hi - 1) } else { (l.lo, l.hi) };
        let mut v = Vec::new();
        for k in 1..8 {
            // pairs of rows stagger, like a real grid
            let mut rows: Vec<i32> = (lo..=hi).collect();
            if k % 2 == 0 {
                rows.reverse();
            }
            for r in rows.into_iter().step_by(if span >= 7 { 2 } else { 1 }) {
                let p = l.cell(l.at + l.sign * k, r);
                if self.road(p) && self.at(p) != LINE {
                    v.push(p);
                }
            }
        }
        v
    }

    /// Fill the distance field: breadth first from the line's approach,
    /// with the line itself closed, so the far side measures the whole lap.
    pub fn prepare(&mut self) {
        let n = (self.w * self.h) as usize;
        let mut dist = vec![u32::MAX; n];
        let idx = |p: P| (p.y * self.w + p.x) as usize;
        let l = self.line;
        let mut q = VecDeque::new();
        for r in l.lo..=l.hi {
            let p = l.cell(l.at - l.sign, r);
            if self.road(p) && self.at(p) != LINE {
                dist[idx(p)] = 1;
                q.push_back(p);
            }
        }
        while let Some(p) = q.pop_front() {
            let d = dist[idx(p)];
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let o = P::new(p.x + dx, p.y + dy);
                    if (dx, dy) == (0, 0) || !self.road(o) || self.at(o) == LINE {
                        continue;
                    }
                    if dist[idx(o)] == u32::MAX {
                        dist[idx(o)] = d + 1;
                        q.push_back(o);
                    }
                }
            }
        }
        let mut lap = 0;
        for r in l.lo..=l.hi {
            let p = l.cell(l.at, r);
            let past = l.cell(l.at + l.sign, r);
            if self.road(p) {
                let d = self.dist_in(&dist, past).map_or(u32::MAX, |d| d + 1);
                dist[idx(p)] = d;
                if d != u32::MAX {
                    lap = lap.max(d);
                }
            }
        }
        self.dist = dist;
        self.lap_len = lap;
    }

    fn dist_in(&self, dist: &[u32], p: P) -> Option<u32> {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            return None;
        }
        Some(dist[(p.y * self.w + p.x) as usize]).filter(|&d| d != u32::MAX)
    }

    /// Problems that make a track unraceable, for the generator, the
    /// editor and loading files.
    pub fn check(&self) -> Result<(), String> {
        let l = self.line;
        if l.hi - l.lo + 1 < 3 {
            return Err("the finish line needs at least 3 cells of road".into());
        }
        if self.grid().len() < 6 {
            return Err("there is no room for six cars past the finish line".into());
        }
        if self.lap_len < 30 {
            return Err("the lap is too short (does the road go all the way round?)".into());
        }
        if self.grid().iter().any(|&p| self.dist(p) == u32::MAX) {
            return Err("the road past the line never comes back to it".into());
        }
        Ok(())
    }

    /// The track as text, the format `parse` reads.
    pub fn to_text(&self) -> String {
        let l = self.line;
        let dir = match (l.vertical, l.sign) {
            (true, 1) => "east",
            (true, _) => "west",
            (false, 1) => "south",
            (false, _) => "north",
        };
        let mut s = format!(
            "# A Grid Prix track. Under map: . is road, F the finish line (one straight\n# row or column), ~ ink and * doodles; anything else is paper.\nname = {}\nlaps = {}\ndirection = {dir}\nmap:\n",
            self.name, self.laps
        );
        for y in 0..self.h {
            let row: String = (0..self.w).map(|x| self.at(P::new(x, y)) as char).collect();
            s.push_str(&row);
            s.push('\n');
        }
        s
    }

    /// Reads a track from text: `key = value` lines, then `map:` and the
    /// map. `.` road, `F` the finish line, `~` ink, `*` doodles, anything
    /// else is paper. `direction` (east, west, south, north) is the way the
    /// race crosses the line.
    pub fn parse(id: &str, text: &str) -> Result<Track, String> {
        let mut name = id.to_string();
        let mut laps = 2u8;
        let mut dir = String::new();
        let mut rows: Vec<&str> = Vec::new();
        let mut in_map = false;
        for line in text.lines() {
            if !in_map {
                let t = line.trim();
                if t.starts_with('#') || t.is_empty() {
                    continue;
                }
                if t == "map:" {
                    in_map = true;
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    match k.trim() {
                        "name" => name = v.trim().to_string(),
                        "laps" => laps = v.trim().parse().unwrap_or(2).clamp(1, 9),
                        "direction" => dir = v.trim().to_lowercase(),
                        _ => {}
                    }
                    continue;
                }
                return Err(format!("unexpected line before map: {t}"));
            }
            rows.push(line);
        }
        let h = rows.len() as i32;
        let w = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0) as i32;
        if w < 10 || h < 8 || w > 200 || h > 120 {
            return Err(format!("the map is {w}x{h}; it must be between 10x8 and 200x120"));
        }
        let mut cells = vec![PAPER; (w * h) as usize];
        let mut line_cells = Vec::new();
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                let b = match c {
                    '.' => ROAD,
                    'F' | 'f' => {
                        line_cells.push(P::new(x as i32, y as i32));
                        LINE
                    }
                    '~' => INK,
                    '*' => DOODLE,
                    _ => PAPER,
                };
                cells[y * w as usize + x] = b;
            }
        }
        let line = line_from(&line_cells, &dir)?;
        let mut t = Track { id: id.to_string(), name, w, h, cells, line, laps, dist: Vec::new(), lap_len: 0 };
        t.prepare();
        t.check()?;
        Ok(t)
    }
}

fn line_from(cells: &[P], dir: &str) -> Result<Line, String> {
    let first = *cells.first().ok_or("no finish line (F cells) on the map")?;
    let (vertical, sign) = match dir {
        "east" | "right" => (true, 1),
        "west" | "left" => (true, -1),
        "south" | "down" => (false, 1),
        "north" | "up" => (false, -1),
        _ => return Err("direction must be east, west, south or north".into()),
    };
    let (at, across): (i32, Vec<i32>) = if vertical {
        (first.x, cells.iter().map(|p| p.y).collect())
    } else {
        (first.y, cells.iter().map(|p| p.x).collect())
    };
    if cells.iter().any(|p| if vertical { p.x != at } else { p.y != at }) {
        return Err("the finish line must be one straight row or column, across the race direction".into());
    }
    let lo = *across.iter().min().unwrap();
    let hi = *across.iter().max().unwrap();
    if (hi - lo + 1) as usize != cells.len() {
        return Err("the finish line has a gap".into());
    }
    Ok(Line { vertical, at, lo, hi, sign })
}

/// A hand-made track: a closed curve through points (x, y, half-width),
/// plus ink blots (x, y, radius). The first point is where the line goes,
/// across the direction towards the second.
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub w: i32,
    pub h: i32,
    pub laps: u8,
    pub pts: &'static [(f32, f32, f32)],
    pub ink: &'static [(f32, f32, f32)],
}

/// Catmull-Rom through closed control points, sampled finely.
fn curve(pts: &[(f32, f32, f32)]) -> Vec<(f32, f32, f32)> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = pts[(i + 2) % n];
        let len = ((p2.0 - p1.0).powi(2) + (p2.1 - p1.1).powi(2)).sqrt();
        let steps = (len * 3.0).ceil().max(2.0) as usize;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let cr = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push((cr(p0.0, p1.0, p2.0, p3.0), cr(p0.1, p1.1, p2.1, p3.1), p1.2 + (p2.2 - p1.2) * t));
        }
    }
    out
}

fn hash(x: i32, y: i32, seed: u64) -> u64 {
    let mut h = seed ^ ((x as u64) << 32 | (y as u32 as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    h
}

/// Rasterise a closed curve into a track. Fails when the road touches
/// itself somewhere other than where it should, or the line won't fit.
pub fn build(id: &str, name: &str, w: i32, h: i32, laps: u8, pts: &[(f32, f32, f32)], ink: &[(f32, f32, f32)], seed: u64) -> Result<Track, String> {
    let c = curve(pts);
    // arc length along the curve, for the "touches itself" test
    let mut arc = vec![0.0f32; c.len()];
    for i in 1..c.len() {
        arc[i] = arc[i - 1] + ((c[i].0 - c[i - 1].0).powi(2) + (c[i].1 - c[i - 1].1).powi(2)).sqrt();
    }
    let total = arc[c.len() - 1];
    for i in 0..c.len() {
        for j in (i + 1)..c.len() {
            let along = (arc[j] - arc[i]).min(total - (arc[j] - arc[i]));
            let gap = c[i].2 + c[j].2 + 2.5;
            if along > gap * 2.2 {
                let d = ((c[i].0 - c[j].0).powi(2) + (c[i].1 - c[j].1).powi(2)).sqrt();
                if d < gap {
                    return Err(format!("the road runs into itself near {:.0},{:.0}", c[i].0, c[i].1));
                }
            }
        }
    }
    let mut cells = vec![PAPER; (w * h) as usize];
    let mut near = vec![f32::MAX; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let mut best = f32::MAX;
            let mut road = false;
            for k in 0..c.len() {
                let (ax, ay, aw) = c[k];
                let (bx, by, _) = c[(k + 1) % c.len()];
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = dx * dx + dy * dy;
                let t = if l2 > 0.0 { (((fx - ax) * dx + (fy - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let d = ((fx - ax - dx * t).powi(2) + (fy - ay - dy * t).powi(2)).sqrt();
                if d <= aw {
                    road = true;
                }
                best = best.min(d - aw);
            }
            let i = (y * w + x) as usize;
            near[i] = best;
            if road {
                cells[i] = ROAD;
            }
        }
    }
    if (0..w).any(|x| cells[x as usize] == ROAD || cells[((h - 1) * w + x) as usize] == ROAD) || (0..h).any(|y| cells[(y * w) as usize] == ROAD || cells[(y * w + w - 1) as usize] == ROAD) {
        return Err("the road runs off the paper".into());
    }
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if cells[i] != PAPER {
                continue;
            }
            let (fx, fy) = (x as f32, y as f32);
            if ink.iter().any(|&(ix, iy, r)| (fx - ix).powi(2) + ((fy - iy) * 1.0).powi(2) <= r * r) {
                cells[i] = INK;
            } else if near[i] > 2.0 && hash(x, y, seed) % 23 == 0 {
                cells[i] = DOODLE;
            }
        }
    }
    // the line: across the road at the first point
    let (p0x, p0y) = (pts[0].0.round() as i32, pts[0].1.round() as i32);
    let n = pts.len();
    let (tx, ty) = (pts[1].0 - pts[n - 1].0, pts[1].1 - pts[n - 1].1);
    let vertical = tx.abs() >= ty.abs();
    let sign = if vertical { tx.signum() as i32 } else { ty.signum() as i32 };
    let road_at = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && cells[(y * w + x) as usize] == ROAD;
    if !road_at(p0x, p0y) {
        return Err("the first point is not on the road".into());
    }
    let (mut lo, mut hi) = if vertical { (p0y, p0y) } else { (p0x, p0x) };
    let on = |a: i32| if vertical { road_at(p0x, a) } else { road_at(a, p0y) };
    while on(lo - 1) {
        lo -= 1;
    }
    while on(hi + 1) {
        hi += 1;
    }
    let at = if vertical { p0x } else { p0y };
    for a in lo..=hi {
        let p = if vertical { P::new(at, a) } else { P::new(a, at) };
        cells[(p.y * w + p.x) as usize] = LINE;
    }
    let line = Line { vertical, at, lo, hi, sign };
    let mut t = Track { id: id.to_string(), name: name.to_string(), w, h, cells, line, laps, dist: Vec::new(), lap_len: 0 };
    t.prepare();
    t.check()?;
    Ok(t)
}

impl Spec {
    pub fn build(&self) -> Track {
        build(self.id, self.name, self.w, self.h, self.laps, self.pts, self.ink, self.id.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64))).unwrap_or_else(|e| panic!("track {}: {e}", self.id))
    }
}

/// A small fast random number generator, so tracks come out the same from
/// the same seed everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const FIRST: [&str; 16] = ["Pencil", "Margin", "Eraser", "Staple", "Ruler", "Compass", "Doodle", "Crayon", "Ink", "Notebook", "Paperclip", "Scribble", "Sharpener", "Blotter", "Chalk", "Folder"];
const SECOND: [&str; 12] = ["Loop", "Ring", "Bend", "Run", "Circuit", "Sweep", "Hook", "Park", "Way", "Twist", "Raceway", "Lap"];

/// A generated track: a blob of random radii around the middle of the
/// paper, smoothed. The same seed always makes the same track.
pub fn generate(seed: u64) -> Track {
    let mut attempt = 0u64;
    loop {
        let mut r = Rng::new(seed.wrapping_add(attempt.wrapping_mul(7919)));
        attempt += 1;
        let w = 54 + r.below(5) as i32 * 4;
        let h = 34 + r.below(4) as i32 * 4;
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let (rx, ry) = (cx - 5.0, cy - 4.0);
        let k = 7 + r.below(7);
        let hw = r.range(1.5, 2.6);
        let mut pts = Vec::new();
        let start = r.range(0.0, std::f32::consts::TAU);
        let clockwise = r.below(2) == 0;
        for i in 0..k {
            let mut a = start + std::f32::consts::TAU * (i as f32 + r.range(-0.25, 0.25)) / k as f32;
            if !clockwise {
                a = -a;
            }
            let rad = if r.f() < 0.25 { r.range(0.3, 0.55) } else { r.range(0.7, 1.0) };
            let width = (hw + r.range(-0.4, 0.6)).max(1.4);
            pts.push((cx + rx * rad * a.cos(), cy + ry * rad * a.sin(), width));
        }
        // start from the point furthest down or up the long side, so the
        // line sits on a straightish bit
        let n = pts.len();
        let best = (0..n)
            .max_by(|&i, &j| {
                let s = |i: usize| {
                    let (a, b) = (pts[(i + n - 1) % n], pts[(i + 1) % n]);
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    dx.abs().max(dy.abs()) / (dx.abs() + dy.abs() + 0.01)
                };
                s(i).total_cmp(&s(j))
            })
            .unwrap_or(0);
        pts.rotate_left(best);
        pts[0].2 = pts[0].2.max(2.0);
        let mut ink = Vec::new();
        for _ in 0..r.below(3) {
            ink.push((r.range(4.0, w as f32 - 4.0), r.range(3.0, h as f32 - 3.0), r.range(1.5, 3.5)));
        }
        let name = format!("{} {}", FIRST[r.below(FIRST.len())], SECOND[r.below(SECOND.len())]);
        let laps = if k > 10 { 1 } else { 2 };
        if let Ok(t) = build(&format!("seed-{seed}"), &name, w, h, laps, &pts, &ink, seed) {
            return t;
        }
        if attempt > 400 {
            // never seen, but a race must have a track
            return builtin()[0].build();
        }
    }
}

/// The hand-made tracks, easiest first.
pub fn builtin() -> &'static [Spec] {
    &crate::tracks::TRACKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_track_builds_and_checks() {
        for s in builtin() {
            let t = s.build();
            assert!(t.check().is_ok(), "{}", s.id);
            assert!(t.lap_len >= 40, "{} lap {}", s.id, t.lap_len);
            // and survives the text format
            let back = Track::parse(s.id, &t.to_text()).unwrap_or_else(|e| panic!("{}: {e}", s.id));
            assert_eq!(back.cells, t.cells, "{}", s.id);
            assert_eq!(back.line, t.line, "{}", s.id);
        }
    }

    #[test]
    fn generated_tracks_are_stable_and_raceable() {
        for seed in 0..40 {
            let a = generate(seed);
            assert!(a.check().is_ok());
            assert_eq!(a.cells, generate(seed).cells);
        }
    }

    #[test]
    fn crossing_and_paths() {
        let t = builtin()[0].build();
        let l = t.line;
        let mid = (l.lo + l.hi) / 2;
        let before = l.cell(l.at - l.sign, mid);
        let past = l.cell(l.at + l.sign, mid);
        let on = l.cell(l.at, mid);
        assert_eq!(t.crossing(before, past).map(|c| c.0), Some(1));
        assert_eq!(t.crossing(before, on).map(|c| c.0), Some(1));
        assert_eq!(t.crossing(past, before).map(|c| c.0), Some(-1));
        assert_eq!(t.crossing(on, past), None);
        assert_eq!(t.path_clear(before, past), None);
        assert!(t.path_clear(before, P::new(-5, -5)).is_some());
    }
}
