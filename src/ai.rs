//! Computer drivers. They plan the race the way a good paper player does:
//! a search over position and velocity (A*) for the fewest turns to the
//! flag, with a lower bound from the track's distance field and the most
//! a car can speed up. Other cars only matter for the first move (you may
//! not land on them). A budget of searched states sets how far ahead a
//! driver sees, and the easy driver also fumbles now and then.

use crate::race::{Legal, Race};
use crate::track::{P, Rng};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Normal, Level::Hard];
    pub fn name(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Normal => "normal",
            Level::Hard => "hard",
        }
    }
    fn budget(self) -> usize {
        match self {
            Level::Easy => 3_000,
            Level::Normal => 40_000,
            Level::Hard => 250_000,
        }
    }
    fn weight(self) -> f32 {
        match self {
            Level::Easy => 2.5,
            Level::Normal => 1.6,
            Level::Hard => 1.15,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct S {
    p: P,
    v: P,
    laps: i8,
}

/// Fewest turns that could cover `d` squares starting at speed `s`.
fn turns_for(d: u32, s: i32) -> u32 {
    if d == 0 {
        return 0;
    }
    let (d, s) = (d as f32, s.max(0) as f32);
    let b = 2.0 * s + 1.0;
    (((-b + (b * b + 8.0 * d).sqrt()) / 2.0).ceil()).max(1.0) as u32
}

/// Whether a car at `p` moving at `v` can brake to a stop without leaving
/// the road. The planner never commits to a first move that can't.
fn can_stop(t: &crate::track::Track, p: P, v: P, memo: &mut HashMap<(P, P), bool>) -> bool {
    if v == P::default() {
        return true;
    }
    if let Some(&b) = memo.get(&(p, v)) {
        return b;
    }
    let mut ok = false;
    'out: for dy in -1..=1 {
        for dx in -1..=1 {
            let nv = P::new(v.x + dx, v.y + dy);
            // only moves that slow down on both axes
            if nv.x.abs() > v.x.abs() || nv.y.abs() > v.y.abs() || nv == v {
                continue;
            }
            let to = p.add(nv);
            if t.path_clear(p, to).is_none() && can_stop(t, to, nv, memo) {
                ok = true;
                break 'out;
            }
        }
    }
    memo.insert((p, v), ok);
    ok
}

/// The change of velocity the car whose turn it is should make.
pub fn choose(race: &Race, level: Level, rng: &mut Rng) -> P {
    let i = race.turn;
    let opts = race.options();
    let ok: Vec<_> = opts.iter().filter(|o| o.legal == Legal::Ok).collect();
    if ok.is_empty() {
        // nothing safe: brake as hard as possible
        return opts.iter().find(|o| o.legal != Legal::Taken).or(opts.first()).map(|o| o.acc).unwrap_or_default();
    }
    if level == Level::Easy && rng.f() < 0.12 {
        // a fumble: any safe move that doesn't go too fast
        let calm: Vec<_> = ok.iter().filter(|o| o.to.sub(race.cars[i].pos).cheb() <= 3).collect();
        if !calm.is_empty() {
            return calm[rng.below(calm.len())].acc;
        }
    }
    plan(race, level).unwrap_or_else(|| {
        // no way through found: the slowest safe move
        ok.iter().min_by_key(|o| o.to.sub(race.cars[i].pos).cheb()).map(|o| o.acc).unwrap()
    })
}

fn plan(race: &Race, level: Level) -> Option<P> {
    let t = &race.track;
    let i = race.turn;
    let car = &race.cars[i];
    let need = race.laps as i32 - car.laps;
    let lap = t.lap_len.max(1);
    let h = |s: &S| -> u32 {
        let left = (need - s.laps as i32 - 1).max(0) as u32;
        let d = t.dist(s.p).min(lap * 2) + left * lap;
        turns_for(d, s.v.cheb())
    };
    let w = level.weight();
    let start = S { p: car.pos, v: car.vel, laps: 0 };
    // state -> (turns, first move)
    let mut seen: HashMap<S, (u32, P)> = HashMap::new();
    let mut open = BinaryHeap::new();
    seen.insert(start, (0, P::default()));
    open.push(Reverse(((h(&start) as f32 * w * 16.0) as u32, 0u32, start.p.x, start.p.y, start.v.x, start.v.y, 0i8)));
    let mut best: Option<(u32, P)> = None;
    let mut expanded = 0;
    while let Some(Reverse((_, g, px, py, vx, vy, laps))) = open.pop() {
        let s = S { p: P::new(px, py), v: P::new(vx, vy), laps };
        if seen.get(&s).is_some_and(|&(sg, _)| sg < g) {
            continue;
        }
        let first = seen[&s].1;
        expanded += 1;
        if expanded > level.budget() {
            break;
        }
        let hs = h(&s);
        if g > 0 && best.is_none_or(|(bh, _)| hs < bh) {
            best = Some((hs, first));
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let v = P::new(vx + dx, vy + dy);
                let to = s.p.add(v);
                if t.path_clear(s.p, to).is_some() {
                    continue;
                }
                if g == 0 && ((to != s.p && race.taken(to, i)) || !can_stop(t, to, v, &mut HashMap::new())) {
                    continue;
                }
                let mut nl = laps;
                if let Some((dir, _)) = t.crossing(s.p, to) {
                    nl += dir as i8;
                }
                let mv = if g == 0 { P::new(dx, dy) } else { first };
                if nl as i32 >= need {
                    // reaches the flag: the search is ordered, take it
                    return Some(mv);
                }
                let n = S { p: to, v, laps: nl };
                let ng = g + 1;
                if seen.get(&n).is_some_and(|&(sg, _)| sg <= ng) {
                    continue;
                }
                seen.insert(n, (ng, mv));
                // a driver's own taste in ties, so the field spreads out
                let taste = ((to.x as u32).wrapping_mul(73_856_093) ^ (to.y as u32).wrapping_mul(19_349_663) ^ (i as u32 + 1).wrapping_mul(83_492_791)) % 7;
                let f = ng as f32 * 16.0 + h(&n) as f32 * w * 16.0 + taste as f32;
                open.push(Reverse((f as u32, ng, to.x, to.y, v.x, v.y, nl)));
            }
        }
    }
    log::debug!("ai {} budget spent after {expanded}, best h {:?}", race.cars[i].name, best.map(|b| b.0));
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::CrashRule;
    use crate::track::builtin;

    #[test]
    fn computer_drivers_finish_every_track() {
        for spec in builtin() {
            let t = spec.build();
            let names: Vec<(String, u8)> = (0..3).map(|k| (format!("c{k}"), k as u8)).collect();
            let mut r = Race::new(t, 1, CrashRule::SpinOut, &names);
            let levels = [Level::Easy, Level::Normal, Level::Hard];
            let mut rng = Rng::new(9);
            while !r.over {
                let acc = choose(&r, levels[r.turn], &mut rng);
                r.apply(acc);
            }
            let hard = &r.cars[2];
            assert!(hard.finished.is_some(), "{}: hard driver did not finish", spec.id);
            assert_eq!(hard.crashes, 0, "{}: hard driver crashed", spec.id);
            eprintln!("{}: lap {} squares; turns {:?}", spec.id, r.track.lap_len, r.cars.iter().map(|c| c.finished.map(|f| f as u32)).collect::<Vec<_>>());
        }
    }
}
