//! Drawing. The race is on graph paper: navy paper with a faint dot at
//! every grid point, the road shaded in pencil, a chequered finish line,
//! and each car's line drawn in its own colour, move by move. Close up a
//! square is two columns by one row (so squares look square); the whole
//! track view packs two squares into each character with half blocks.

use crate::app::{ANIM, App, Kind, Overlay, Role, SETUP_START, Screen, ordinal};
use crate::race::{Legal, Race, acc_key};
use crate::track::{DOODLE, INK, LINE, P, ROAD, Track};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

pub const CAR: [(u8, u8, u8); 6] = [(235, 70, 60), (70, 140, 250), (245, 205, 50), (60, 210, 220), (240, 120, 205), (250, 150, 45)];
const PAPER_BG: Color = Color::Rgb(22, 27, 42);
const PAPER_DOT: Color = Color::Rgb(52, 62, 88);
const ROAD_BG: Color = Color::Rgb(70, 72, 80);
const ROAD_DOT: Color = Color::Rgb(118, 122, 132);
const INK_BG: Color = Color::Rgb(16, 20, 70);
const INK_FG: Color = Color::Rgb(40, 52, 140);
const DOODLE_FG: Color = Color::Rgb(84, 98, 140);
const TEXT: Color = Color::Rgb(210, 214, 222);
const DIM: Color = Color::Rgb(130, 136, 150);
const ACCENT: Color = Color::Rgb(250, 190, 70);

pub fn car_color(i: u8) -> Color {
    let (r, g, b) = CAR[i as usize % 6];
    Color::Rgb(r, g, b)
}

fn mix(c: Color, k: f32, base: (u8, u8, u8)) -> Color {
    match c {
        Color::Rgb(r, g, b) => {
            let m = |a: u8, b: u8| (a as f32 * k + b as f32 * (1.0 - k)) as u8;
            Color::Rgb(m(r, base.0), m(g, base.1), m(b, base.2))
        }
        c => c,
    }
}

fn dim_car(i: u8, k: f32) -> Color {
    mix(car_color(i), k, (70, 72, 80))
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(PAPER_BG)), area);
    app.hit.clear();
    match app.screen {
        Screen::Title => draw_title(f, app, area),
        Screen::Setup => draw_setup(f, app, area),
        Screen::Browse => draw_browse(f, app, area),
        Screen::Lobby => draw_lobby(f, app, area),
        Screen::Race | Screen::Results => draw_race(f, app, area),
    }
    match app.overlay {
        Overlay::Help => draw_help(f, area),
        Overlay::Menu => draw_menu(f, app, area),
        Overlay::None => {}
    }
}

// ---- the title ----

const FONT: [(char, [&str; 5]); 6] = [
    ('G', [" ###", "#   ", "# ##", "#  #", " ###"]),
    ('R', ["### ", "#  #", "### ", "# # ", "#  #"]),
    ('I', ["###", " # ", " # ", " # ", "###"]),
    ('D', ["### ", "#  #", "#  #", "#  #", "### "]),
    ('P', ["### ", "#  #", "### ", "#   ", "#   "]),
    ('X', ["#   #", " # # ", "  #  ", " # # ", "#   #"]),
];

/// The logo, in half blocks: each letter pixel `scale` columns wide.
fn logo(buf: &mut Buffer, area: Rect, top: u16, scale: u16) {
    let word = "GRID PRIX";
    let mut cols: Vec<Option<[bool; 5]>> = Vec::new();
    let mut colour_of = Vec::new();
    for (k, ch) in word.chars().enumerate() {
        if ch == ' ' {
            cols.extend([None, None]);
            colour_of.extend([0, 0]);
            continue;
        }
        let g = FONT.iter().find(|(c, _)| *c == ch).unwrap().1;
        for x in 0..g[0].len() {
            let mut c = [false; 5];
            for (y, row) in g.iter().enumerate() {
                c[y] = row.as_bytes()[x] == b'#';
            }
            cols.push(Some(c));
            colour_of.push(k);
        }
        cols.push(None);
        colour_of.push(k);
    }
    let w = cols.len() as u16 * scale;
    let x0 = area.x + area.width.saturating_sub(w) / 2;
    for (i, c) in cols.iter().enumerate() {
        let col = car_color((colour_of[i] % 6) as u8);
        for s in 0..scale {
            let x = x0 + i as u16 * scale + s;
            if x >= area.right() {
                continue;
            }
            for r in 0..3u16 {
                let top_px = c.is_some_and(|c| c.get(r as usize * 2).copied().unwrap_or(false));
                let bot_px = c.is_some_and(|c| c.get(r as usize * 2 + 1).copied().unwrap_or(false));
                let (ch, fg, bg) = match (top_px, bot_px) {
                    (true, true) => ("█", col, PAPER_BG),
                    (true, false) => ("▀", col, PAPER_BG),
                    (false, true) => ("▄", col, PAPER_BG),
                    _ => (" ", PAPER_BG, PAPER_BG),
                };
                let y = top + r;
                if y < area.bottom() {
                    buf[(x, y)].set_symbol(ch).set_style(Style::default().fg(fg).bg(bg));
                }
            }
        }
    }
}

fn draw_title(f: &mut Frame, app: &App, area: Rect) {
    paper(f.buffer_mut(), area);
    let top = area.y + area.height.saturating_sub(20) / 2;
    let scale = if area.width >= 90 { 2 } else { 1 };
    logo(f.buffer_mut(), area, top, scale);
    let tag = "racing on graph paper, one square at a time";
    center(f, area, top + 4, Line::styled(tag, Style::default().fg(DIM).add_modifier(Modifier::ITALIC)));
    // a chequered strip
    let w = 30u16.min(area.width);
    let x0 = area.x + (area.width - w) / 2;
    for i in 0..w {
        let c = if i % 2 == 0 { Color::Rgb(230, 230, 230) } else { Color::Rgb(20, 20, 20) };
        if top + 6 < area.bottom() {
            f.buffer_mut()[(x0 + i, top + 6)].set_symbol("▀").set_style(Style::default().fg(c).bg(if i % 2 == 1 { Color::Rgb(230, 230, 230) } else { Color::Rgb(20, 20, 20) }));
        }
    }
    let items = ["Race", "Host a race on the local network", "Join a race on the local network", "How to play", "Quit"];
    for (i, it) in items.iter().enumerate() {
        let sel = i == app.title_sel;
        let style = if sel { Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT) };
        let text = if sel { format!(" ▶ {it} ") } else { format!("   {it} ") };
        center(f, area, top + 9 + i as u16 * 2, Line::styled(text, style));
    }
    status(f, app, area);
}

fn center(f: &mut Frame, area: Rect, y: u16, line: Line) {
    if y >= area.bottom() {
        return;
    }
    let w = line.width() as u16;
    let x = area.x + area.width.saturating_sub(w) / 2;
    f.render_widget(Paragraph::new(line), Rect::new(x, y, w.min(area.width), 1));
}

/// The bottom line: the latest message.
fn status(f: &mut Frame, app: &App, area: Rect) {
    if app.msg.is_empty() || area.height < 2 {
        return;
    }
    let r = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    f.render_widget(Paragraph::new(Line::styled(format!(" {}", app.msg), Style::default().fg(ACCENT))).style(Style::default().bg(Color::Rgb(12, 15, 26))), r);
}

/// Plain graph paper over an area.
fn paper(buf: &mut Buffer, area: Rect) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let dot = (x - area.x) % 2 == 0 && (y - area.y) % 2 == 0;
            buf[(x, y)].set_symbol(if dot { "·" } else { " " }).set_style(Style::default().fg(Color::Rgb(36, 44, 64)).bg(PAPER_BG));
        }
    }
}

// ---- setup and lobby ----

fn draw_setup(f: &mut Frame, app: &App, area: Rect) {
    let left = Rect::new(area.x + 1, area.y, 46.min(area.width.saturating_sub(1)), area.height.saturating_sub(1));
    let mut lines = vec![Line::styled(if app.hosting() { "HOSTING A RACE" } else { "THE RACE" }, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)), Line::raw("")];
    let row = |sel: bool, label: &str, value: String| -> Line<'static> {
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
        Line::from(vec![Span::styled(format!("{label:<9}"), Style::default().fg(DIM)), Span::styled(if sel { format!("◀ {value} ▶") } else { format!("  {value}  ") }, st)])
    };
    lines.push(row(app.setup_sel == 0, "Track", app.pick_label()));
    let laps = if app.laps == 0 { format!("{} (the track's)", app.preview.laps) } else { app.laps.to_string() };
    lines.push(row(app.setup_sel == 1, "Laps", laps));
    let rule = match app.rule {
        crate::race::CrashRule::SpinOut => "spin out, sit out a turn",
        crate::race::CrashRule::Wreck => "out of the race",
    };
    lines.push(row(app.setup_sel == 2, "Crashes", rule.into()));
    lines.push(Line::raw(""));
    lines.push(Line::styled("Drivers", Style::default().fg(DIM)));
    for (i, (name, color, what)) in app.driver_rows().into_iter().enumerate() {
        let sel = app.setup_sel == 3 + i;
        let off = app.drivers[i].kind == Kind::Off;
        let editing = app.editing == Some(i);
        let name_txt = if editing { format!("{name}▏") } else { name };
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else if off { Style::default().fg(DIM) } else { Style::default().fg(TEXT) };
        lines.push(Line::from(vec![
            Span::styled(" ██ ", Style::default().fg(if off { Color::Rgb(60, 64, 80) } else { car_color(color) })),
            Span::styled(format!("{name_txt:<17}"), st.add_modifier(if editing { Modifier::UNDERLINED } else { Modifier::empty() })),
            Span::styled(format!(" {what}"), Style::default().fg(DIM)),
        ]));
    }
    lines.push(Line::raw(""));
    let st = if app.setup_sel == SETUP_START { Style::default().fg(Color::Black).bg(Color::Rgb(90, 220, 120)).add_modifier(Modifier::BOLD) } else { Style::default().fg(Color::Rgb(90, 220, 120)) };
    lines.push(Line::styled("  ▶ START THE RACE  ", st));
    lines.push(Line::raw(""));
    let help = match app.setup_sel {
        0 => "◀ ▶ choose a track, R a new random one, E save it to edit",
        1 => "◀ ▶ how many laps",
        2 => "◀ ▶ what leaving the road costs",
        s if (3..SETUP_START).contains(&s) => "◀ ▶ who drives; Enter renames a player",
        _ => "Enter starts. Esc goes back.",
    };
    lines.push(Line::styled(help, Style::default().fg(DIM)));
    if let Some((t, name)) = app.records.best(&app.preview.id, app.laps_now()) {
        lines.push(Line::styled(format!("Best here: {t:.2} turns, {name}"), Style::default().fg(DIM)));
    }
    if app.hosting() {
        lines.push(Line::styled("Tab: show the invite ticket for internet play", Style::default().fg(DIM)));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), left);
    // the track, small
    let right = Rect::new(left.right() + 1, area.y + 1, area.width.saturating_sub(left.width + 3), area.height.saturating_sub(3));
    if right.width >= 20 {
        braille_track(f.buffer_mut(), right, &app.preview);
        let info = format!("{}: {} squares a lap", app.preview.name, app.preview.lap_len);
        let y = (right.y + (app.preview.h as u16).div_ceil(4) + 1).min(area.bottom().saturating_sub(2));
        f.render_widget(Paragraph::new(Line::styled(info, Style::default().fg(DIM))), Rect::new(right.x, y, right.width, 1));
    }
    status(f, app, area);
}

/// A thumbnail: road as Braille dots, the line in white.
fn braille_track(buf: &mut Buffer, area: Rect, t: &Track) {
    let cw = (t.w as u16).div_ceil(2).min(area.width);
    let ch = (t.h as u16).div_ceil(4).min(area.height);
    let x0 = area.x + (area.width - cw) / 2;
    for cy in 0..ch {
        for cx in 0..cw {
            let mut bits = 0u32;
            let mut line = false;
            const MAP: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
            for (dy, row) in MAP.iter().enumerate() {
                for (dx, bit) in row.iter().enumerate() {
                    let p = P::new(cx as i32 * 2 + dx as i32, cy as i32 * 4 + dy as i32);
                    match t.at(p) {
                        ROAD => bits |= bit,
                        LINE => {
                            bits |= bit;
                            line = true;
                        }
                        _ => {}
                    }
                }
            }
            if bits != 0 {
                let c = char::from_u32(0x2800 + bits).unwrap_or(' ');
                buf[(x0 + cx, area.y + cy)].set_char(c).set_style(Style::default().fg(if line { Color::White } else { Color::Rgb(150, 156, 170) }).bg(PAPER_BG));
            }
        }
    }
}

fn draw_browse(f: &mut Frame, app: &App, area: Rect) {
    let hosts = app.listener.as_ref().map(|l| l.hosts()).unwrap_or_default();
    let mut lines = vec![Line::styled("JOIN A RACE", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)), Line::raw("")];
    if hosts.is_empty() {
        lines.push(Line::styled("Looking for races on your network...", Style::default().fg(DIM)));
    }
    for (i, h) in hosts.iter().enumerate() {
        let sel = i == app.browse_sel && app.ticket.is_empty();
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
        let what = if h.beacon.in_game { "racing" } else { "in the lobby" };
        lines.push(Line::styled(format!(" {}'s race: {} driver(s), {what} ", h.beacon.name, h.beacon.players), st));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("Or type or paste an invite ticket and press Enter:", Style::default().fg(DIM)));
    let shown: String = if app.ticket.len() > area.width as usize - 6 { format!("…{}", &app.ticket[app.ticket.len() - (area.width as usize - 8)..]) } else { app.ticket.clone() };
    lines.push(Line::styled(format!(" {shown}▏"), Style::default().fg(TEXT)));
    lines.push(Line::raw(""));
    lines.push(Line::styled("↑ ↓ pick, Enter joins, Esc goes back", Style::default().fg(DIM)));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), Rect::new(area.x + 2, area.y + 1, area.width.saturating_sub(4), area.height.saturating_sub(2)));
    status(f, app, area);
}

fn draw_lobby(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![Line::styled("ON THE GRID", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)), Line::raw("")];
    match &app.lobby {
        Some((track, laps, seats)) => {
            lines.push(Line::styled(format!("{track}, {laps} lap{}", if *laps == 1 { "" } else { "s" }), Style::default().fg(TEXT)));
            lines.push(Line::raw(""));
            for s in seats {
                lines.push(Line::from(vec![
                    Span::styled(" ██ ", Style::default().fg(car_color(s.color))),
                    Span::styled(format!("{:<17}", s.name), Style::default().fg(TEXT)),
                    Span::styled(format!(" {}", s.what), Style::default().fg(DIM)),
                ]));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled("The host starts the race. Esc leaves.", Style::default().fg(DIM)));
        }
        None => lines.push(Line::styled("Reaching the host...", Style::default().fg(DIM))),
    }
    f.render_widget(Paragraph::new(lines), Rect::new(area.x + 2, area.y + 1, area.width.saturating_sub(4), area.height.saturating_sub(2)));
    status(f, app, area);
}

// ---- the race ----

const SIDE: u16 = 26;

fn draw_race(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(race) = app.race.clone() else { return };
    let side = if area.width >= 70 { SIDE.min(area.width / 3) } else { 0 };
    let map = Rect::new(area.x, area.y, area.width - side, area.height.saturating_sub(1));
    let focus_car = app.anim.as_ref().map_or(race.turn, |a| a.car);
    let show_opts = app.my_turn() && app.anim.is_none();
    let overview = app.overview;
    let mut cells = Cells::new(&race, app, show_opts);
    if overview {
        draw_overview(f.buffer_mut(), map, &race, &mut cells, app);
    } else {
        draw_close(f.buffer_mut(), map, &race, &mut cells, app, focus_car);
    }
    if side > 0 {
        draw_side(f, app, &race, Rect::new(area.right() - side, area.y, side, area.height.saturating_sub(1)));
    }
    if app.screen == Screen::Results {
        draw_results(f, app, &race, map);
    }
    let bar = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    let text = if app.msg.is_empty() {
        let c = &race.cars[race.turn];
        if race.over {
            String::new()
        } else if app.my_turn() {
            format!("{}: your move. Keypad 1-9 or QWE/ASD/ZXC, arrows and Enter, or click.", c.name)
        } else if app.hosting() || matches!(app.role, Role::Local) {
            if matches!(app.seats.get(race.turn), Some(Kind::Computer(_))) { format!("{} is thinking...", c.name) } else { format!("Waiting for {}...", c.name) }
        } else {
            format!("Waiting for {}...", c.name)
        }
    } else {
        app.msg.clone()
    };
    let col = race.cars.get(race.turn).map_or(ACCENT, |c| car_color(c.color));
    f.render_widget(Paragraph::new(Line::from(vec![Span::styled(" ■ ", Style::default().fg(col)), Span::styled(text, Style::default().fg(TEXT))])).style(Style::default().bg(Color::Rgb(12, 15, 26))), bar);
}

/// What each square shows, worked out once and drawn by either view.
struct Cells {
    w: i32,
    /// Per square: a trail colour (car index and brightness), a mark.
    trail: Vec<Option<(u8, bool, bool)>>,
    cars: Vec<(P, u8, P, usize)>,
    opts: Vec<(P, Legal, u8, bool)>,
    aim: Vec<P>,
}

fn segment(a: P, b: P, mut f: impl FnMut(P)) {
    let d = b.sub(a);
    let n = d.cheb() * 2;
    for i in 0..=n {
        let t = if n == 0 { 0.0 } else { i as f32 / n as f32 };
        f(P::new((a.x as f32 + d.x as f32 * t).round() as i32, (a.y as f32 + d.y as f32 * t).round() as i32));
    }
}

impl Cells {
    fn new(race: &Race, app: &App, show_opts: bool) -> Cells {
        let t = &race.track;
        let mut trail = vec![None; (t.w * t.h) as usize];
        let idx = |p: P| if p.x >= 0 && p.y >= 0 && p.x < t.w && p.y < t.h { Some((p.y * t.w + p.x) as usize) } else { None };
        let anim = app.anim.as_ref();
        let k = anim.map_or(1.0, |a| (a.at.elapsed().as_secs_f32() / ANIM.as_secs_f32()).min(1.0));
        // the car on turn is drawn last, on top
        let mut order: Vec<usize> = (0..race.cars.len()).filter(|&i| i != race.turn).collect();
        order.push(race.turn);
        for &ci in &order {
            let c = &race.cars[ci];
            let n = c.path.len();
            let animating = anim.is_some_and(|a| a.car == ci);
            for s in 1..n {
                if animating && s == n - 1 {
                    // only as far as the car has got
                    let a = c.path[s - 1];
                    let b = c.path[s];
                    let to = P::new(a.x + ((b.x - a.x) as f32 * k).round() as i32, a.y + ((b.y - a.y) as f32 * k).round() as i32);
                    segment(a, to, |p| {
                        if let Some(i) = idx(p) {
                            trail[i] = Some((c.color, true, false));
                        }
                    });
                    continue;
                }
                let recent = s + 6 >= n;
                segment(c.path[s - 1], c.path[s], |p| {
                    if let Some(i) = idx(p) {
                        trail[i] = Some((c.color, recent, false));
                    }
                });
                if let Some(i) = idx(c.path[s - 1]) {
                    trail[i] = Some((c.color, recent, true));
                }
            }
        }
        let cars = race
            .cars
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.out || c.crashes > 0)
            .map(|(i, c)| {
                let pos = match anim {
                    Some(a) if a.car == i => P::new(a.from.x + ((a.to.x - a.from.x) as f32 * k).round() as i32, a.from.y + ((a.to.y - a.from.y) as f32 * k).round() as i32),
                    _ => c.pos,
                };
                (pos, c.color, c.vel, i)
            })
            .collect();
        let mut opts = Vec::new();
        let mut aim = Vec::new();
        if show_opts {
            let c = &race.cars[race.turn];
            for o in race.options() {
                let sel = o.acc == app.cursor;
                if sel {
                    segment(c.pos, o.to, |p| aim.push(p));
                }
                opts.push((o.to, o.legal, acc_key(o.acc), sel));
            }
        }
        Cells { w: t.w, trail, cars, opts, aim }
    }
}

fn arrow(v: P) -> &'static str {
    match (v.x.signum(), v.y.signum()) {
        (0, 0) => "●",
        (1, 0) => "▶",
        (-1, 0) => "◀",
        (0, -1) => "▲",
        (0, 1) => "▼",
        (1, -1) => "◥",
        (-1, -1) => "◤",
        (1, 1) => "◢",
        _ => "◣",
    }
}

fn draw_close(buf: &mut Buffer, area: Rect, race: &Race, cells: &mut Cells, app: &mut App, focus: usize) {
    let t = &race.track;
    let vw = (area.width / 2) as i32;
    let vh = area.height as i32;
    let c = &race.cars[focus];
    let look = c.pos.add(P::new(c.vel.x * 2, c.vel.y * 2));
    let cam = |len: i32, view: i32, at: i32| if len <= view { -(view - len) / 2 } else { (at - view / 2).clamp(0, len - view) };
    let cx = cam(t.w, vw, look.x);
    let cy = cam(t.h, vh, look.y);
    for sy in 0..vh {
        for sx in 0..vw {
            let p = P::new(cx + sx, cy + sy);
            let x = area.x + sx as u16 * 2;
            let y = area.y + sy as u16;
            let (a, b, st) = square(t, cells, p);
            buf[(x, y)].set_symbol(a).set_style(st.0);
            buf[(x + 1, y)].set_symbol(b).set_style(st.1);
            app.hit.push((x, y, p));
        }
    }
}

type Look = (&'static str, &'static str, (Style, Style));

/// How one square looks close up: two characters and their styles.
fn square(t: &Track, cells: &Cells, p: P) -> Look {
    let cell = t.at(p);
    let on_map = p.x >= 0 && p.y >= 0 && p.x < t.w && p.y < t.h;
    let i = (p.y * cells.w + p.x) as usize;
    let bg = match cell {
        ROAD => ROAD_BG,
        LINE => {
            if (p.x + p.y) % 2 == 0 {
                Color::Rgb(225, 225, 225)
            } else {
                Color::Rgb(25, 25, 25)
            }
        }
        INK => INK_BG,
        _ => PAPER_BG,
    };
    let s = Style::default().bg(bg);
    let mut look: Look = match cell {
        ROAD => ("·", " ", (s.fg(ROAD_DOT), s)),
        LINE => (" ", " ", (s, s)),
        INK => ("~", " ", (s.fg(INK_FG), s)),
        DOODLE => (["✿", "☆", "♥", "✎", "◌"][((p.x * 7 + p.y * 13) % 5) as usize], " ", (s.fg(DOODLE_FG), s)),
        _ => ("·", " ", (s.fg(PAPER_DOT), s)),
    };
    if !on_map {
        look = (" ", " ", (s, s));
    }
    if on_map && let Some((car, recent, point)) = cells.trail[i] {
        let fg = if recent { car_color(car) } else { dim_car(car, 0.55) };
        look.0 = if point { "•" } else { "∙" };
        look.2.0 = look.2.0.fg(fg);
    }
    if cells.aim.contains(&p) {
        look.0 = "∙";
        look.2.0 = look.2.0.fg(Color::White);
    }
    for &(to, legal, key, sel) in &cells.opts {
        if to != p {
            continue;
        }
        let k: &'static str = ["1", "2", "3", "4", "5", "6", "7", "8", "9"][key as usize - 1];
        look = match (legal, sel) {
            (Legal::Ok, true) => (k, "◂", (Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD), Style::default().fg(Color::Black).bg(ACCENT))),
            (Legal::Ok, false) => (k, " ", (Style::default().fg(Color::White).bg(Color::Rgb(60, 110, 70)).add_modifier(Modifier::BOLD), Style::default().bg(Color::Rgb(60, 110, 70)))),
            (Legal::Crash, s) => (k, "×", (Style::default().fg(Color::Rgb(255, 120, 110)).bg(if s { Color::Rgb(120, 30, 30) } else { bg }), Style::default().fg(Color::Rgb(255, 90, 80)).bg(if s { Color::Rgb(120, 30, 30) } else { bg }))),
            (Legal::Taken, _) => (k, " ", (Style::default().fg(DIM).bg(bg), Style::default().bg(bg))),
        };
    }
    for &(pos, color, vel, idx) in &cells.cars {
        if pos == p {
            let n: &'static str = ["1", "2", "3", "4", "5", "6"][idx % 6];
            let st = Style::default().fg(Color::Black).bg(car_color(color)).add_modifier(Modifier::BOLD);
            look = (arrow(vel), n, (st, st));
        }
    }
    look
}

/// The whole track at once: two squares per character, top and bottom.
fn draw_overview(buf: &mut Buffer, area: Rect, race: &Race, cells: &mut Cells, app: &mut App) {
    let t = &race.track;
    let ox = area.x as i32 + (area.width as i32 - t.w).max(0) / 2;
    let oy = area.y as i32 + (area.height as i32 * 2 - t.h).max(0) / 4;
    let colour = |p: P| -> Color {
        if p.x < 0 || p.y < 0 || p.x >= t.w || p.y >= t.h {
            return PAPER_BG;
        }
        for &(pos, color, _, _) in &cells.cars {
            if pos == p {
                return car_color(color);
            }
        }
        for &(to, legal, _, sel) in &cells.opts {
            if to == p {
                return match (legal, sel) {
                    (_, true) => Color::White,
                    (Legal::Ok, _) => Color::Rgb(90, 170, 100),
                    (Legal::Crash, _) => Color::Rgb(170, 50, 50),
                    _ => DIM,
                };
            }
        }
        if cells.aim.contains(&p) {
            return Color::Rgb(200, 200, 200);
        }
        let i = (p.y * t.w + p.x) as usize;
        if let Some((car, recent, _)) = cells.trail[i] {
            return if recent { dim_car(car, 0.8) } else { dim_car(car, 0.45) };
        }
        match t.at(p) {
            ROAD => ROAD_BG,
            LINE => {
                if (p.x + p.y) % 2 == 0 {
                    Color::Rgb(225, 225, 225)
                } else {
                    Color::Rgb(25, 25, 25)
                }
            }
            INK => INK_BG,
            DOODLE => Color::Rgb(34, 40, 60),
            _ => PAPER_BG,
        }
    };
    for row in 0..area.height as i32 {
        for col in 0..area.width as i32 {
            let x = col + area.x as i32 - ox;
            let y0 = (row + area.y as i32 - oy) * 2;
            let (top, bot) = (colour(P::new(x, y0)), colour(P::new(x, y0 + 1)));
            let (sx, sy) = ((area.x as i32 + col) as u16, (area.y as i32 + row) as u16);
            buf[(sx, sy)].set_symbol("▀").set_style(Style::default().fg(top).bg(bot));
            app.hit.push((sx, sy, P::new(x, y0)));
        }
    }
}

fn draw_side(f: &mut Frame, app: &App, race: &Race, area: Rect) {
    let mut lines = vec![
        Line::styled(race.track.name.clone(), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Line::styled(format!("{} lap{}, round {}", race.laps, if race.laps == 1 { "" } else { "s" }, race.round), Style::default().fg(DIM)),
        Line::raw(""),
    ];
    for (place, &i) in race.standings().iter().enumerate() {
        let c = &race.cars[i];
        let turn = i == race.turn && !race.over;
        let name_st = if turn { Style::default().fg(Color::Black).bg(car_color(c.color)).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT) };
        let name: String = c.name.chars().take(area.width as usize - 6).collect();
        lines.push(Line::from(vec![
            Span::styled(format!("{} ", place + 1), Style::default().fg(DIM)),
            Span::styled(format!("{}", i + 1), Style::default().fg(Color::Black).bg(car_color(c.color)).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(name, name_st),
        ]));
        let state = if let Some(t) = c.finished {
            format!("flag in {t:.2}")
        } else if c.out {
            "out of the race".into()
        } else if c.skip > 0 {
            "spun out".into()
        } else {
            let lap = (c.laps + 1).clamp(1, race.laps as i32);
            format!("lap {lap}/{}  speed {}", race.laps, c.vel.cheb())
        };
        lines.push(Line::styled(format!("    {state}"), Style::default().fg(DIM)));
    }
    lines.push(Line::raw(""));
    if let Some((t, name)) = app.records.best(&race.track.id, race.laps) {
        lines.push(Line::styled(format!("Best: {t:.2}, {name}"), Style::default().fg(DIM)));
    }
    let h = area.height as usize;
    let keys = ["7 8 9  Q W E", "4 5 6  A S D", "1 2 3  Z X C", "", "Tab whole track", "H help  Esc menu"];
    let pad = h.saturating_sub(lines.len() + keys.len());
    lines.extend(std::iter::repeat_n(Line::raw(""), pad));
    for k in keys {
        lines.push(Line::styled(k, Style::default().fg(DIM)));
    }
    let r = Rect::new(area.x + 1, area.y, area.width - 1, area.height);
    f.render_widget(Paragraph::new(lines).style(Style::default().bg(Color::Rgb(14, 18, 30))), r);
    f.render_widget(Block::default().borders(Borders::LEFT).border_style(Style::default().fg(Color::Rgb(40, 48, 70)).bg(Color::Rgb(14, 18, 30))), Rect::new(area.x, area.y, 1, area.height));
}

fn draw_results(f: &mut Frame, app: &App, race: &Race, map: Rect) {
    let n = race.cars.len() as u16;
    let w = 46.min(map.width);
    let h = (n + 9).min(map.height);
    let r = Rect::new(map.x + (map.width - w) / 2, map.y + (map.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    let mut lines = vec![Line::raw("")];
    for (place, &i) in race.standings().iter().enumerate() {
        let c = &race.cars[i];
        let res = match c.finished {
            Some(t) => format!("{t:6.2} turns"),
            None if c.out => "  out".into(),
            None => "   -".into(),
        };
        let name: String = c.name.chars().take(18).collect();
        lines.push(Line::from(vec![
            Span::styled(format!(" {:>4} ", ordinal(place + 1)), Style::default().fg(if place == 0 { ACCENT } else { DIM })),
            Span::styled(format!("{}", i + 1), Style::default().fg(Color::Black).bg(car_color(c.color)).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(format!("{name:<18}"), Style::default().fg(TEXT)),
            Span::styled(res, Style::default().fg(TEXT)),
        ]));
    }
    lines.push(Line::raw(""));
    if let Some((name, t)) = &app.new_best {
        lines.push(Line::styled(format!(" A new best on this track: {name}, {t:.2}!"), Style::default().fg(ACCENT)));
    }
    let keys = match app.role {
        Role::Guest { .. } => " Waiting for the host. Esc leaves.",
        _ if app.demo => " Any key ends the show.",
        _ => " Enter: setup   R: race again   Esc: title",
    };
    lines.push(Line::styled(keys, Style::default().fg(DIM)));
    let title = if race.cars.iter().any(|c| c.finished.is_some()) { " CHEQUERED FLAG " } else { " RACE OVER " };
    f.render_widget(
        Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title(Span::styled(title, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))).border_style(Style::default().fg(ACCENT))).style(Style::default().bg(Color::Rgb(14, 18, 30))),
        r,
    );
}

fn draw_help(f: &mut Frame, area: Rect) {
    let text = vec![
        Line::styled("HOW TO RACE ON PAPER", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Line::raw(""),
        Line::raw("Your car keeps moving the way it moved last turn. Each turn you may"),
        Line::raw("change that by one square in any direction, or not at all: nine"),
        Line::raw("choices, shown around the square you would reach by coasting (5)."),
        Line::raw(""),
        Line::raw("Leave the road and you spin out where you left it, stopped, and sit"),
        Line::raw("out a turn. No two cars may stop on the same square. Brake early!"),
        Line::raw("First across the chequered line after the last lap takes the flag;"),
        Line::raw("cars that cross in the same round are split by who got there first."),
        Line::raw(""),
        Line::styled("KEYS", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Line::raw("  7 8 9    Q W E     the nine moves, laid out like the squares:"),
        Line::raw("  4 5 6    A S D     8 is one more square up, 2 one more down,"),
        Line::raw("  1 2 3    Z X C     5 keeps your speed and direction"),
        Line::raw("  arrows and Enter, a click on a square, or a gamepad's d-pad and A"),
        Line::raw("  Tab: the whole track   M: sound   Esc: menu"),
        Line::raw(""),
        Line::styled("Any key to go back", Style::default().fg(DIM)),
    ];
    let w = 74.min(area.width);
    let h = (text.len() as u16 + 2).min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(text).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ACCENT))).style(Style::default().bg(Color::Rgb(14, 18, 30)).fg(TEXT)), r);
}

fn draw_menu(f: &mut Frame, app: &App, area: Rect) {
    let items = app.menu_items();
    let w = 30.min(area.width);
    let h = (items.len() as u16 + 2).min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let st = if i == app.menu_sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
            Line::styled(format!(" {it:<26}"), st)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ACCENT))).style(Style::default().bg(Color::Rgb(14, 18, 30))), r);
}
