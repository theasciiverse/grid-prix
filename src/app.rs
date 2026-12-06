//! Screens and turns: the title, the race setup (which is also the host's
//! lobby), the race itself with whoever's turn it is, results, and the
//! guest's side of a LAN race.

use crate::ai::{self, Level};
use crate::audio::{Audio, Sfx};
use crate::input::Ev;
use crate::lan;
use crate::net::{self, ClientId, Cmd, Evt, Net};
use crate::proto::{Msg, Seat};
use crate::race::{self, CrashRule, Event, Legal, Race};
use crate::store::{self, Kv, Records};
use crate::track::{self, P, Rng, Track};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use std::time::{Duration, Instant};

pub const ANIM: Duration = Duration::from_millis(260);
const THINK: Duration = Duration::from_millis(380);
const PING: Duration = Duration::from_secs(2);
pub const SLOTS: usize = 6;

pub const COLOR_NAMES: [&str; SLOTS] = ["Red", "Blue", "Yellow", "Cyan", "Pink", "Orange"];
pub const CPU_NAMES: [&str; 10] = ["Graphite Gus", "Rosa Rubber", "Kim Compass", "Rick Ruler", "Stella Staple", "Inky Ida", "Penny Protractor", "Clip Carlos", "Hilda Highlighter", "Sid Sharpener"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Human,
    Computer(Level),
    /// A seat for a LAN guest; `Some` once someone sits in it.
    Remote(Option<ClientId>),
    Off,
}

impl Kind {
    pub fn label(self) -> String {
        match self {
            Kind::Human => "at this keyboard".into(),
            Kind::Computer(l) => format!("computer, {}", l.name()),
            Kind::Remote(None) => "open seat (LAN)".into(),
            Kind::Remote(Some(_)) => "on the LAN".into(),
            Kind::Off => "off".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Driver {
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Setup,
    Browse,
    /// A guest waiting in the host's lobby.
    Lobby,
    Race,
    Results,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Help,
    Menu,
}

pub enum Role {
    Local,
    Host { ticket: Option<String> },
    Guest { seat: Option<u8> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Title,
    Race,
    Demo,
    Host,
    Browse,
    Join,
}

/// A track on the setup list.
pub enum Pick {
    Builtin(usize),
    File(String, Box<Track>),
    Random(u64),
}

pub struct Anim {
    pub car: usize,
    pub from: P,
    pub to: P,
    pub at: Instant,
}

pub struct App {
    pub screen: Screen,
    pub overlay: Overlay,
    pub title_sel: usize,
    pub setup_sel: usize,
    pub menu_sel: usize,
    pub drivers: Vec<Driver>,
    pub picks: Vec<Pick>,
    pub pick: usize,
    pub preview: Track,
    pub laps: u8,
    pub rule: CrashRule,
    pub race: Option<Race>,
    /// Who drives each car of the race.
    pub seats: Vec<Kind>,
    pub cursor: P,
    pub overview: bool,
    pub anim: Option<Anim>,
    think_at: Instant,
    pub msg: String,
    pub role: Role,
    net: Option<Net>,
    pub listener: Option<lan::Listener>,
    pub ticket: String,
    pub browse_sel: usize,
    pub lobby: Option<(String, u8, Vec<Seat>)>,
    pub editing: Option<usize>,
    pub demo: bool,
    pub exit: bool,
    pub audio: Audio,
    pub records: Records,
    pub new_best: Option<(String, f32)>,
    rng: Rng,
    last_ping: Instant,
    results_at: Option<Instant>,
    pub my_name: String,
    /// Map cells under the mouse: filled in by the renderer each frame.
    pub hit: Vec<(u16, u16, P)>,
}

pub fn version_string() -> String {
    format!("Grid Prix {}", env!("CARGO_PKG_VERSION"))
}

pub fn clean_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() && *c != '|').take(16).collect();
    t.trim().to_string()
}

fn login_name() -> String {
    let n = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    let n = clean_name(&n);
    if n.is_empty() || n == "root" { "Player 1".into() } else { n }
}

fn level_from(s: &str) -> Level {
    Level::ALL.into_iter().find(|l| l.name() == s).unwrap_or_default()
}

impl App {
    pub fn new(start: Start, audio: Audio, ticket: Option<String>, seed: u64) -> App {
        let settings = Kv::load("settings.txt");
        let my_name = settings.get("name").map(clean_name).filter(|n| !n.is_empty()).unwrap_or_else(login_name);
        let mut drivers = vec![
            Driver { name: my_name.clone(), kind: Kind::Human },
            Driver { name: CPU_NAMES[0].into(), kind: Kind::Computer(Level::Normal) },
            Driver { name: CPU_NAMES[1].into(), kind: Kind::Computer(Level::Normal) },
            Driver { name: CPU_NAMES[2].into(), kind: Kind::Computer(Level::Normal) },
            Driver { name: "Player 5".into(), kind: Kind::Off },
            Driver { name: "Player 6".into(), kind: Kind::Off },
        ];
        for (i, d) in drivers.iter_mut().enumerate() {
            if let Some(v) = settings.get(&format!("driver{}", i + 1)) {
                let (kind, name) = v.split_once(' ').unwrap_or((v, ""));
                d.kind = match kind {
                    "human" => Kind::Human,
                    "off" => Kind::Off,
                    k => Kind::Computer(level_from(k)),
                };
                if !clean_name(name).is_empty() {
                    d.name = clean_name(name);
                }
            }
        }
        let mut picks: Vec<Pick> = (0..track::builtin().len()).map(Pick::Builtin).collect();
        if let Some(dir) = store::tracks_dir()
            && let Ok(rd) = std::fs::read_dir(&dir)
        {
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
            files.sort();
            for p in files {
                let id = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| Track::parse(&id, &t)) {
                    Ok(t) => picks.push(Pick::File(id, Box::new(t))),
                    Err(e) => log::warn!("track {}: {e}", p.display()),
                }
            }
        }
        let random_seed = if start == Start::Demo { seed % 100_000 } else { settings.get("seed").and_then(|s| s.parse().ok()).unwrap_or(seed % 100_000) };
        picks.push(Pick::Random(random_seed));
        let want = settings.get("track").unwrap_or("coffee-ring").to_string();
        let pick = picks.iter().position(|p| match p {
            Pick::Builtin(i) => track::builtin()[*i].id == want,
            Pick::File(id, _) => *id == want,
            Pick::Random(_) => want == "random",
        });
        let mut app = App {
            screen: Screen::Title,
            overlay: Overlay::None,
            title_sel: 0,
            setup_sel: 0,
            menu_sel: 0,
            drivers,
            picks,
            pick: pick.unwrap_or(0),
            preview: track::builtin()[0].build(),
            laps: settings.get("laps").and_then(|s| s.parse().ok()).unwrap_or(0),
            rule: if settings.get("crashes") == Some("wreck") { CrashRule::Wreck } else { CrashRule::SpinOut },
            race: None,
            seats: Vec::new(),
            cursor: P::default(),
            overview: false,
            anim: None,
            think_at: Instant::now(),
            msg: String::new(),
            role: Role::Local,
            net: None,
            listener: None,
            ticket: String::new(),
            browse_sel: 0,
            lobby: None,
            editing: None,
            demo: false,
            exit: false,
            audio,
            records: Records::load(),
            new_best: None,
            rng: Rng::new(seed),
            last_ping: Instant::now(),
            results_at: None,
            my_name,
            hit: Vec::new(),
        };
        app.refresh_preview();
        match start {
            Start::Title => {}
            Start::Race => app.start_race(),
            Start::Demo => {
                app.demo = true;
                app.start_demo();
            }
            Start::Host => app.host(),
            Start::Browse => app.browse(),
            Start::Join => {
                if let Some(t) = ticket {
                    app.ticket = t;
                    app.browse();
                    app.join_ticket();
                }
            }
        }
        app
    }

    pub fn save_settings(&self) {
        if self.demo {
            return;
        }
        let mut kv = Kv::default();
        kv.set("name", &self.my_name);
        kv.set("track", self.pick_id());
        kv.set("laps", self.laps);
        kv.set("crashes", if self.rule == CrashRule::Wreck { "wreck" } else { "spin" });
        if let Some(Pick::Random(s)) = self.picks.last() {
            kv.set("seed", s);
        }
        for (i, d) in self.drivers.iter().enumerate() {
            let k = match d.kind {
                Kind::Human => "human".to_string(),
                Kind::Computer(l) => l.name().to_string(),
                _ => "off".to_string(),
            };
            kv.set(&format!("driver{}", i + 1), format!("{k} {}", d.name));
        }
        kv.save("settings.txt", "Grid Prix settings, written by the setup screen");
    }

    fn pick_id(&self) -> String {
        match &self.picks[self.pick] {
            Pick::Builtin(i) => track::builtin()[*i].id.to_string(),
            Pick::File(id, _) => id.clone(),
            Pick::Random(_) => "random".into(),
        }
    }

    pub fn refresh_preview(&mut self) {
        self.preview = match &self.picks[self.pick] {
            Pick::Builtin(i) => track::builtin()[*i].build(),
            Pick::File(_, t) => (**t).clone(),
            Pick::Random(s) => track::generate(*s),
        };
    }

    /// The lap count in effect: the setting, or the track's own (0).
    pub fn laps_now(&self) -> u8 {
        if self.laps == 0 { self.preview.laps } else { self.laps }
    }

    pub fn hosting(&self) -> bool {
        matches!(self.role, Role::Host { .. })
    }

    pub fn say(&mut self, m: impl Into<String>) {
        self.msg = m.into();
        log::info!("msg: {}", self.msg);
    }

    // ---- starting things ----

    fn start_demo(&mut self) {
        let n = track::builtin().len();
        self.pick = self.rng.below(n);
        self.refresh_preview();
        let mut names: Vec<usize> = (0..CPU_NAMES.len()).collect();
        for i in (1..names.len()).rev() {
            names.swap(i, self.rng.below(i + 1));
        }
        for (i, d) in self.drivers.iter_mut().enumerate() {
            d.kind = Kind::Computer([Level::Hard, Level::Normal, Level::Hard, Level::Easy, Level::Normal, Level::Hard][i]);
            d.name = CPU_NAMES[names[i]].into();
        }
        self.laps = 1;
        self.start_race();
    }

    pub fn start_race(&mut self) {
        let mut seats = Vec::new();
        let mut names = Vec::new();
        for (i, d) in self.drivers.iter().enumerate() {
            match d.kind {
                Kind::Off | Kind::Remote(None) => {}
                k => {
                    seats.push(k);
                    names.push((d.name.clone(), i as u8));
                }
            }
        }
        if seats.is_empty() {
            self.say("Nobody is driving: set a driver to this keyboard or the computer.");
            return;
        }
        self.save_settings();
        let race = Race::new(self.preview.clone(), self.laps_now(), self.rule, &names);
        log::info!("race on {} ({} laps, {:?}) with {:?}", race.track.id, race.laps, race.rule, names);
        self.race = Some(race);
        self.seats = seats;
        self.screen = Screen::Race;
        self.overlay = Overlay::None;
        self.anim = None;
        self.new_best = None;
        self.results_at = None;
        self.cursor = P::default();
        self.think_at = Instant::now() + THINK * 2;
        self.say("");
        self.turn_started();
        self.send_race();
    }

    fn turn_started(&mut self) {
        let Some(r) = &self.race else { return };
        if r.over {
            return;
        }
        self.cursor = P::default();
        let name = r.cars[r.turn].name.clone();
        let mine = self.my_turn();
        if mine {
            let humans = self.seats.iter().filter(|k| **k == Kind::Human).count();
            if humans > 1 || matches!(self.role, Role::Guest { .. }) || self.hosting() {
                self.audio.play(Sfx::YourTurn);
            }
            if self.msg.is_empty() || humans > 1 {
                self.msg = format!("{name}: your move. Keypad 1-9, or arrows and Enter.");
            }
        }
    }

    /// Whether this keyboard should be choosing the move now.
    pub fn my_turn(&self) -> bool {
        let Some(r) = &self.race else { return false };
        if r.over || self.screen != Screen::Race {
            return false;
        }
        match self.role {
            Role::Guest { seat } => seat.is_some_and(|s| s as usize == r.turn),
            _ => self.seats.get(r.turn) == Some(&Kind::Human),
        }
    }

    pub fn host(&mut self) {
        self.stop_net();
        self.role = Role::Host { ticket: None };
        self.net = Some(Net::host(self.my_name.clone()));
        // give the guests a seat or two to start with
        let opens = self.drivers.iter().filter(|d| matches!(d.kind, Kind::Remote(_))).count();
        if opens == 0 {
            for d in self.drivers.iter_mut().skip(1) {
                if matches!(d.kind, Kind::Off | Kind::Computer(_)) {
                    d.kind = Kind::Remote(None);
                    d.name = "Open seat".into();
                    break;
                }
            }
        }
        self.screen = Screen::Setup;
        self.setup_sel = 0;
        self.say("Hosting: players on your network see this race under Join. Tab shows an invite ticket.");
        self.send_lobby();
    }

    pub fn browse(&mut self) {
        self.stop_net();
        self.screen = Screen::Browse;
        self.browse_sel = 0;
        self.listener = match lan::Listener::start(lan::PORT) {
            Ok(l) => Some(l),
            Err(e) => {
                self.say(format!("Can't listen for LAN races ({e}); paste a ticket instead."));
                None
            }
        };
    }

    fn join(&mut self, addr: iroh::EndpointAddr) {
        self.listener = None;
        self.role = Role::Guest { seat: None };
        self.net = Some(Net::join(addr, self.my_name.clone()));
        self.lobby = None;
        self.screen = Screen::Lobby;
        self.say("Connecting...");
    }

    fn join_ticket(&mut self) {
        match net::decode_ticket(&self.ticket) {
            Ok(a) => self.join(a),
            Err(e) => self.say(e),
        }
    }

    pub fn stop_net(&mut self) {
        if self.net.take().is_some() {
            log::info!("network closed");
        }
        self.listener = None;
        self.role = Role::Local;
        for d in &mut self.drivers {
            if matches!(d.kind, Kind::Remote(_)) {
                d.kind = Kind::Off;
            }
        }
    }

    fn to_title(&mut self) {
        self.stop_net();
        self.race = None;
        self.screen = Screen::Title;
        self.overlay = Overlay::None;
        self.msg.clear();
    }

    // ---- the network ----

    fn send(&self, c: Cmd) {
        if let Some(n) = &self.net {
            n.send(c);
        }
    }

    fn lobby_seats(&self, for_client: Option<ClientId>) -> Vec<Seat> {
        self.drivers
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind != Kind::Off)
            .map(|(i, d)| Seat {
                name: d.name.clone(),
                color: i as u8,
                what: match d.kind {
                    Kind::Remote(Some(c)) if Some(c) == for_client => "you".into(),
                    Kind::Human => "host's keyboard".into(),
                    k => k.label(),
                },
            })
            .collect()
    }

    fn send_lobby(&self) {
        if !self.hosting() {
            return;
        }
        let name = self.preview.name.clone();
        for d in &self.drivers {
            if let Kind::Remote(Some(c)) = d.kind {
                self.send(Cmd::SendTo(c, Msg::Lobby { track: name.clone(), laps: self.laps_now(), seats: self.lobby_seats(Some(c)) }));
            }
        }
        let players = 1 + self.drivers.iter().filter(|d| matches!(d.kind, Kind::Remote(Some(_)))).count();
        self.send(Cmd::Beacon { players: players as u8, in_game: self.screen == Screen::Race });
    }

    fn send_race(&self) {
        if !self.hosting() {
            return;
        }
        let Some(r) = &self.race else { return };
        for (car, k) in self.seats.iter().enumerate() {
            if let Kind::Remote(Some(c)) = k {
                self.send(Cmd::SendTo(*c, Msg::Race { race: r.clone(), seat: car as u8 }));
            }
        }
        // guests who are watching (none: every guest has a seat)
    }

    fn poll_net(&mut self) {
        let mut evts = Vec::new();
        if let Some(n) = &self.net {
            while let Some(e) = n.poll() {
                evts.push(e);
            }
        }
        for e in evts {
            log::debug!("net {e:?}");
            self.on_net(e);
        }
        if self.net.is_some() && self.last_ping.elapsed() >= PING {
            self.last_ping = Instant::now();
            self.send(Cmd::Broadcast(Msg::Ping));
        }
    }

    fn on_net(&mut self, e: Evt) {
        match e {
            Evt::Hosting { id } => log::info!("hosting as {id}"),
            Evt::Ticket(t) => {
                if let Role::Host { ticket } = &mut self.role {
                    *ticket = Some(t);
                }
            }
            Evt::Connected => self.say("Connected. Waiting for the host..."),
            Evt::Failed(m) => {
                self.to_title();
                self.say(format!("Network: {m}"));
            }
            Evt::Disconnected => {
                self.to_title();
                self.say("The host has gone.");
            }
            Evt::ClientJoined { client, name } => {
                let name = clean_name(&name);
                if self.screen == Screen::Race {
                    self.send(Cmd::SendTo(client, Msg::Reject { reason: "a race is under way; try again when it ends".into() }));
                    self.send(Cmd::Kick(client));
                    return;
                }
                let Some(i) = self.drivers.iter().position(|d| d.kind == Kind::Remote(None)) else {
                    self.send(Cmd::SendTo(client, Msg::Reject { reason: "no open seat in this race".into() }));
                    self.send(Cmd::Kick(client));
                    return;
                };
                self.drivers[i] = Driver { name: if name.is_empty() { format!("Player {}", i + 1) } else { name.clone() }, kind: Kind::Remote(Some(client)) };
                self.send(Cmd::SendTo(client, Msg::Welcome { seat: i as u8 }));
                self.say(format!("{} took the {} car.", self.drivers[i].name, COLOR_NAMES[i]));
                self.audio.play(Sfx::Select);
                self.send_lobby();
            }
            Evt::ClientLeft { client } => {
                if let Some(d) = self.drivers.iter_mut().find(|d| d.kind == Kind::Remote(Some(client))) {
                    let name = d.name.clone();
                    d.kind = Kind::Remote(None);
                    d.name = "Open seat".into();
                    self.say(format!("{name} left."));
                }
                for k in &mut self.seats {
                    if *k == Kind::Remote(Some(client)) {
                        *k = Kind::Computer(Level::Normal);
                    }
                }
                self.send_lobby();
            }
            Evt::ClientMsg { client, msg } => match msg {
                Msg::Move { acc, moves } => {
                    let ok = self.race.as_ref().is_some_and(|r| !r.over && r.moves == moves && self.seats.get(r.turn) == Some(&Kind::Remote(Some(client))));
                    if ok && self.anim.is_none() {
                        self.play_move(acc);
                    } else if ok {
                        // finish the animation first, then play it
                        self.anim = None;
                        self.play_move(acc);
                    }
                }
                Msg::Ping => {}
                other => log::warn!("unexpected from client {client}: {other:?}"),
            },
            Evt::HostMsg(m) => match m {
                Msg::Welcome { seat } => {
                    self.role = Role::Guest { seat: Some(seat) };
                    self.say(format!("You drive the {} car.", COLOR_NAMES[seat as usize % SLOTS]));
                }
                Msg::Lobby { track, laps, seats } => {
                    self.lobby = Some((track, laps, seats));
                    if self.screen != Screen::Lobby {
                        self.screen = Screen::Lobby;
                        self.race = None;
                    }
                }
                Msg::Race { race, seat } => self.guest_race(race, seat),
                Msg::Reject { reason } => {
                    self.to_title();
                    self.say(format!("The host said no: {reason}"));
                }
                _ => {}
            },
        }
    }

    fn guest_race(&mut self, race: Race, seat: u8) {
        self.role = Role::Guest { seat: Some(seat) };
        let mut race = race;
        race.track.prepare();
        let mover = self.race.as_ref().filter(|old| old.moves + 1 == race.moves).map(|old| old.turn);
        let fresh = self.race.as_ref().is_none_or(|old| race.moves < old.moves || race.moves == 0);
        if fresh {
            self.screen = Screen::Race;
            self.overlay = Overlay::None;
            self.anim = None;
            self.say("");
        }
        let events = race.last.clone();
        self.race = Some(race);
        if let Some(car) = mover {
            self.animate(car);
        }
        self.react(&events);
        if self.race.as_ref().is_some_and(|r| r.over) {
            self.results_at = Some(Instant::now() + ANIM * 3);
        }
        self.turn_started();
    }

    // ---- playing ----

    fn animate(&mut self, car: usize) {
        let Some(r) = &self.race else { return };
        let path = &r.cars[car].path;
        // a car that sat out has two equal points at the end
        let mut k = path.len() - 1;
        while k > 0 && r.last.iter().any(|e| matches!(e, Event::Sat { car: c } if *c == car)) && path[k] == path[k - 1] && k + 1 == path.len() {
            k -= 1;
            break;
        }
        if k == 0 {
            return;
        }
        self.anim = Some(Anim { car, from: path[k - 1], to: path[k], at: Instant::now() });
    }

    fn play_move(&mut self, acc: P) {
        let Some(r) = &mut self.race else { return };
        let car = r.turn;
        r.apply(acc);
        let events = r.last.clone();
        let over = r.over;
        self.animate(car);
        self.react(&events);
        self.think_at = Instant::now() + ANIM + if self.demo { THINK / 3 } else { THINK };
        if over {
            self.finish_race();
        }
        self.send_race();
        self.turn_started();
    }

    /// Sounds and words for what just happened.
    fn react(&mut self, events: &[Event]) {
        let Some(r) = &self.race else { return };
        let mut say = None;
        let mut sounds = Vec::new();
        for e in events {
            match *e {
                Event::Moved { car } => sounds.push(Sfx::Engine(r.cars[car].vel.cheb().clamp(0, 7) as u8)),
                Event::SpunOut { car } => {
                    sounds.push(Sfx::SpinOut);
                    say = Some(format!("{} spun out and sits out a turn!", r.cars[car].name));
                }
                Event::Wrecked { car } => {
                    sounds.push(Sfx::SpinOut);
                    say = Some(format!("{} left the road. That's the end of their race.", r.cars[car].name));
                }
                Event::Stuck { car } => say = Some(format!("{} is boxed in and has to stop.", r.cars[car].name)),
                Event::Sat { car } => {
                    if say.is_none() {
                        say = Some(format!("{} sits out this turn.", r.cars[car].name));
                    }
                }
                Event::Lap { car, lap } => {
                    sounds.push(Sfx::Lap);
                    say = Some(format!("{} starts lap {} of {}.", r.cars[car].name, lap + 1, r.laps));
                }
                Event::Finished { car, place } => {
                    sounds.push(Sfx::Flag);
                    let t = r.cars[car].finished.unwrap_or(0.0);
                    say = Some(if place == 1 {
                        format!("{} takes the flag in {t:.2} turns!", r.cars[car].name)
                    } else {
                        format!("{} finishes {} in {t:.2} turns.", r.cars[car].name, ordinal(place))
                    });
                }
                Event::Over => {}
            }
        }
        for s in sounds {
            self.audio.play(s);
        }
        if let Some(s) = say {
            self.say(s);
        } else if events.iter().any(|e| matches!(e, Event::Moved { .. })) {
            self.msg.clear();
        }
    }

    fn finish_race(&mut self) {
        let Some(r) = &self.race else { return };
        self.results_at = Some(Instant::now() + ANIM * 4);
        if self.demo {
            return;
        }
        let mut best = None;
        for (i, c) in r.cars.iter().enumerate() {
            if self.seats.get(i) == Some(&Kind::Human)
                && let Some(t) = c.finished
                && best.as_ref().is_none_or(|(_, bt)| t < *bt)
            {
                best = Some((c.name.clone(), t));
            }
        }
        if let Some((name, t)) = best {
            let id = r.track.id.clone();
            let laps = r.laps;
            if self.records.offer(&id, laps, t, &name) {
                self.new_best = Some((name, t));
            }
        }
        self.send_lobby();
    }

    /// Called every frame.
    pub fn tick(&mut self) {
        self.poll_net();
        if let Some(a) = &self.anim
            && a.at.elapsed() >= ANIM
        {
            self.anim = None;
        }
        if let Some(at) = self.results_at
            && Instant::now() >= at
            && self.anim.is_none()
        {
            self.results_at = None;
            self.screen = Screen::Results;
            self.overlay = Overlay::None;
            self.think_at = Instant::now() + Duration::from_secs(6);
        }
        if self.screen == Screen::Results && self.demo && Instant::now() >= self.think_at {
            self.start_demo();
        }
        if self.screen != Screen::Race || self.anim.is_some() || self.overlay == Overlay::Menu {
            return;
        }
        if matches!(self.role, Role::Guest { .. }) {
            return;
        }
        let Some(r) = &self.race else { return };
        if r.over {
            return;
        }
        if let Some(Kind::Computer(level)) = self.seats.get(r.turn).copied()
            && Instant::now() >= self.think_at
        {
            // computers alone on track hurry up
            let humans = self.seats.iter().enumerate().any(|(i, k)| !matches!(k, Kind::Computer(_)) && r.cars[i].racing());
            let t0 = Instant::now();
            let acc = ai::choose(r, level, &mut self.rng);
            log::debug!("ai {} {:?} chose {:?} in {:?}", r.cars[r.turn].name, level, acc, t0.elapsed());
            self.play_move(acc);
            if !humans && !self.demo {
                self.think_at = Instant::now() + ANIM;
            }
        }
    }

    fn choose(&mut self, acc: P) {
        if !self.my_turn() {
            return;
        }
        let Some(r) = &self.race else { return };
        let opts = r.options();
        let Some(o) = opts.iter().find(|o| o.acc == acc) else { return };
        if o.legal == Legal::Taken && opts.iter().any(|o| o.legal != Legal::Taken) {
            self.say("Another car is on that square.");
            return;
        }
        if let Role::Guest { .. } = self.role {
            let moves = r.moves;
            self.send(Cmd::Broadcast(Msg::Move { acc, moves }));
            return;
        }
        self.anim = None;
        self.play_move(acc);
    }

    // ---- input ----

    pub fn on_event(&mut self, ev: Ev) {
        if let Ev::Key(KeyCode::Char('c'), m) = ev
            && m.contains(KeyModifiers::CONTROL)
        {
            self.exit = true;
            return;
        }
        if self.demo {
            // Tab switches the view, any other key leaves the demo
            match ev {
                Ev::Key(KeyCode::Tab, _) => self.overview = !self.overview,
                Ev::Key(..) => self.exit = true,
                _ => {}
            }
            return;
        }
        if let Some(i) = self.editing {
            self.edit_name(i, ev);
            return;
        }
        if self.overlay == Overlay::Help {
            if matches!(ev, Ev::Key(..) | Ev::Click(..)) {
                self.overlay = Overlay::None;
            }
            return;
        }
        if self.overlay == Overlay::Menu {
            self.on_menu(ev);
            return;
        }
        if let Ev::Key(KeyCode::Char('m'), _) = ev
            && self.screen != Screen::Browse
        {
            self.audio.toggle_mute();
            self.say(if self.audio.muted { "Sound off." } else { "Sound on." });
            return;
        }
        match self.screen {
            Screen::Title => self.on_title(ev),
            Screen::Setup => self.on_setup(ev),
            Screen::Browse => self.on_browse(ev),
            Screen::Lobby => {
                if let Ev::Key(KeyCode::Esc | KeyCode::Char('q'), _) = ev {
                    self.to_title();
                }
            }
            Screen::Race => self.on_race(ev),
            Screen::Results => self.on_results(ev),
        }
    }

    fn on_title(&mut self, ev: Ev) {
        const N: usize = 5;
        match ev {
            Ev::Key(KeyCode::Up | KeyCode::Char('k'), _) => self.title_sel = (self.title_sel + N - 1) % N,
            Ev::Key(KeyCode::Down | KeyCode::Char('j'), _) => self.title_sel = (self.title_sel + 1) % N,
            Ev::Key(KeyCode::Enter | KeyCode::Char(' '), _) => match self.title_sel {
                0 => {
                    self.screen = Screen::Setup;
                    self.setup_sel = SETUP_START;
                    self.msg.clear();
                }
                1 => self.host(),
                2 => self.browse(),
                3 => self.overlay = Overlay::Help,
                _ => self.exit = true,
            },
            Ev::Key(KeyCode::Char('h' | '?'), _) => self.overlay = Overlay::Help,
            Ev::Key(KeyCode::Esc | KeyCode::Char('q'), _) => self.exit = true,
            _ => {}
        }
        if matches!(ev, Ev::Key(KeyCode::Up | KeyCode::Down, _)) {
            self.audio.play(Sfx::Select);
        }
    }

    fn cycle_kind(&mut self, i: usize, dir: i32) {
        let mut order = vec![Kind::Human, Kind::Computer(Level::Easy), Kind::Computer(Level::Normal), Kind::Computer(Level::Hard)];
        if self.hosting() {
            order.push(Kind::Remote(None));
        }
        order.push(Kind::Off);
        let d = &self.drivers[i];
        if matches!(d.kind, Kind::Remote(Some(_))) {
            self.say("A LAN player sits there.");
            return;
        }
        let at = order.iter().position(|k| *k == d.kind).unwrap_or(0) as i32;
        let next = order[(at + dir).rem_euclid(order.len() as i32) as usize];
        if i == 0 && next == Kind::Off && self.drivers.iter().skip(1).all(|d| d.kind == Kind::Off) {
            return;
        }
        let was = self.drivers[i].kind;
        self.drivers[i].kind = next;
        let name = &mut self.drivers[i].name;
        let was_cpu = CPU_NAMES.contains(&name.as_str());
        match next {
            Kind::Human if was_cpu || !matches!(was, Kind::Human) => {
                *name = if i == 0 { self.my_name.clone() } else { format!("Player {}", i + 1) };
            }
            Kind::Computer(_) if !was_cpu => {
                let used: Vec<String> = self.drivers.iter().map(|d| d.name.clone()).collect();
                let n = CPU_NAMES.iter().find(|c| !used.iter().any(|u| u == *c)).unwrap_or(&CPU_NAMES[i]);
                self.drivers[i].name = n.to_string();
            }
            Kind::Remote(None) => self.drivers[i].name = "Open seat".into(),
            _ => {}
        }
    }

    fn on_setup(&mut self, ev: Ev) {
        let rows = SETUP_START + 1;
        let sel = self.setup_sel;
        let dir = match ev {
            Ev::Key(KeyCode::Left | KeyCode::Char('a'), _) => -1,
            Ev::Key(KeyCode::Right | KeyCode::Char('d'), _) => 1,
            _ => 0,
        };
        match ev {
            Ev::Key(KeyCode::Up | KeyCode::Char('w' | 'k'), _) => self.setup_sel = (sel + rows - 1) % rows,
            Ev::Key(KeyCode::Down | KeyCode::Char('s' | 'j'), _) => self.setup_sel = (sel + 1) % rows,
            Ev::Key(KeyCode::Esc | KeyCode::Char('q'), _) => {
                self.save_settings();
                self.to_title();
                return;
            }
            Ev::Key(KeyCode::Char('h' | '?'), _) => self.overlay = Overlay::Help,
            Ev::Key(KeyCode::Tab, _) => {
                if let Role::Host { ticket } = &self.role {
                    self.msg = match ticket {
                        Some(t) => format!("Invite ticket: {t}"),
                        None => "The ticket is still being made...".into(),
                    };
                }
            }
            Ev::Key(KeyCode::Char('r'), _) if sel == 0 => {
                let seed = self.rng.next() % 100_000;
                let last = self.picks.len() - 1;
                self.picks[last] = Pick::Random(seed);
                self.pick = last;
                self.refresh_preview();
            }
            Ev::Key(KeyCode::Char('e'), _) if sel == 0 => self.export_track(),
            _ => {}
        }
        if dir != 0 {
            match sel {
                0 => {
                    self.pick = (self.pick as i32 + dir).rem_euclid(self.picks.len() as i32) as usize;
                    self.refresh_preview();
                }
                1 => self.laps = ((self.laps as i32 + dir).rem_euclid(6)) as u8,
                2 => self.rule = if self.rule == CrashRule::SpinOut { CrashRule::Wreck } else { CrashRule::SpinOut },
                s if (3..3 + SLOTS).contains(&s) => self.cycle_kind(s - 3, dir),
                _ => {}
            }
            self.audio.play(Sfx::Select);
        }
        if let Ev::Key(KeyCode::Enter | KeyCode::Char(' '), _) = ev {
            match sel {
                s if (3..3 + SLOTS).contains(&s) => {
                    if self.drivers[s - 3].kind == Kind::Human {
                        self.editing = Some(s - 3);
                    } else {
                        self.cycle_kind(s - 3, 1);
                    }
                }
                SETUP_START => self.start_race(),
                _ => self.setup_sel = SETUP_START,
            }
        }
        if let Ev::Click(..) = ev {
            // clicks only matter on the race map
        }
        self.send_lobby();
    }

    /// Writes the setup's track as a text file, for editing by hand.
    fn export_track(&mut self) {
        let Some(dir) = store::tracks_dir() else { return };
        let id = match &self.picks[self.pick] {
            Pick::Random(s) => format!("random-{s}"),
            _ => self.pick_id(),
        };
        let path = dir.join(format!("{id}.txt"));
        match std::fs::write(&path, self.preview.to_text()) {
            Ok(()) => self.say(format!("Saved as {}: edit it, and it joins the list next time.", path.display())),
            Err(e) => self.say(format!("Could not save the track: {e}")),
        }
    }

    fn edit_name(&mut self, i: usize, ev: Ev) {
        let name = &mut self.drivers[i].name;
        match ev {
            Ev::Key(KeyCode::Enter | KeyCode::Esc, _) => {
                *name = clean_name(name);
                if name.is_empty() {
                    *name = format!("Player {}", i + 1);
                }
                if i == 0 {
                    self.my_name = name.clone();
                }
                self.editing = None;
                self.save_settings();
                self.send_lobby();
            }
            Ev::Key(KeyCode::Backspace, _) => {
                name.pop();
            }
            Ev::Key(KeyCode::Char(c), m) if !m.contains(KeyModifiers::CONTROL) && name.chars().count() < 16 => name.push(c),
            Ev::Paste(s) => {
                name.push_str(&s);
                *name = clean_name(name);
            }
            _ => {}
        }
    }

    fn on_browse(&mut self, ev: Ev) {
        let hosts = self.listener.as_ref().map(|l| l.hosts()).unwrap_or_default();
        match ev {
            Ev::Key(KeyCode::Esc, _) => self.to_title(),
            Ev::Key(KeyCode::Up, _) => self.browse_sel = self.browse_sel.saturating_sub(1),
            Ev::Key(KeyCode::Down, _) => self.browse_sel = (self.browse_sel + 1).min(hosts.len().saturating_sub(1)),
            Ev::Key(KeyCode::Enter, _) => {
                if !self.ticket.trim().is_empty() {
                    self.join_ticket();
                } else if let Some(h) = hosts.get(self.browse_sel) {
                    let a = h.addr();
                    self.join(a);
                }
            }
            Ev::Key(KeyCode::Backspace, _) => {
                self.ticket.pop();
            }
            Ev::Key(KeyCode::Char(c), m) if !m.contains(KeyModifiers::CONTROL) => self.ticket.push(c),
            Ev::Paste(s) => self.ticket.push_str(s.trim()),
            _ => {}
        }
    }

    fn on_menu(&mut self, ev: Ev) {
        let items = self.menu_items();
        match ev {
            Ev::Key(KeyCode::Up, _) => self.menu_sel = (self.menu_sel + items.len() - 1) % items.len(),
            Ev::Key(KeyCode::Down, _) => self.menu_sel = (self.menu_sel + 1) % items.len(),
            Ev::Key(KeyCode::Esc, _) => self.overlay = Overlay::None,
            Ev::Key(KeyCode::Enter | KeyCode::Char(' '), _) => {
                self.overlay = Overlay::None;
                match items[self.menu_sel] {
                    "Back to the setup" => {
                        self.race = None;
                        self.screen = Screen::Setup;
                        self.send_lobby();
                    }
                    "Leave the race" | "Quit to the title" => self.to_title(),
                    "Quit the game" => self.exit = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn menu_items(&self) -> Vec<&'static str> {
        match self.role {
            Role::Guest { .. } => vec!["Keep racing", "Leave the race", "Quit the game"],
            _ => vec!["Keep racing", "Back to the setup", "Quit to the title", "Quit the game"],
        }
    }

    fn on_race(&mut self, ev: Ev) {
        let keymove = |c: char| -> Option<u8> {
            Some(match c {
                '1'..='9' => c as u8 - b'0',
                'q' => 7,
                'w' => 8,
                'e' => 9,
                'a' => 4,
                's' => 5,
                'd' => 6,
                'z' => 1,
                'x' => 2,
                'c' => 3,
                _ => return None,
            })
        };
        match ev {
            Ev::Key(KeyCode::Esc, _) => {
                self.overlay = Overlay::Menu;
                self.menu_sel = 0;
            }
            Ev::Key(KeyCode::Tab | KeyCode::Char('v'), _) => self.overview = !self.overview,
            Ev::Key(KeyCode::Char('h' | '?'), _) => self.overlay = Overlay::Help,
            Ev::Key(KeyCode::Char(c), m) if !m.contains(KeyModifiers::CONTROL) => {
                if let Some(acc) = keymove(c.to_ascii_lowercase()).and_then(race::key_acc) {
                    self.cursor = acc;
                    self.choose(acc);
                }
            }
            Ev::Key(KeyCode::Up, _) => self.cursor.y = (self.cursor.y - 1).max(-1),
            Ev::Key(KeyCode::Down, _) => self.cursor.y = (self.cursor.y + 1).min(1),
            Ev::Key(KeyCode::Left, _) => self.cursor.x = (self.cursor.x - 1).max(-1),
            Ev::Key(KeyCode::Right, _) => self.cursor.x = (self.cursor.x + 1).min(1),
            Ev::Key(KeyCode::Enter, _) => {
                let c = self.cursor;
                self.choose(c);
            }
            Ev::Click(x, y) => {
                let target = self.hit.iter().find(|&&(hx, hy, _)| (hx == x || hx + 1 == x) && hy == y).map(|h| h.2);
                if let (Some(t), Some(r)) = (target, &self.race)
                    && let Some(o) = r.options().into_iter().find(|o| o.to == t)
                {
                    self.cursor = o.acc;
                    self.choose(o.acc);
                }
            }
            _ => {}
        }
    }

    fn on_results(&mut self, ev: Ev) {
        match ev {
            Ev::Key(KeyCode::Enter | KeyCode::Char(' '), _) => {
                if matches!(self.role, Role::Guest { .. }) {
                    return;
                }
                self.race = None;
                self.screen = Screen::Setup;
                self.setup_sel = SETUP_START;
                self.send_lobby();
            }
            Ev::Key(KeyCode::Char('r'), _) if !matches!(self.role, Role::Guest { .. }) => self.start_race(),
            Ev::Key(KeyCode::Esc | KeyCode::Char('q'), _) => self.to_title(),
            Ev::Key(KeyCode::Tab | KeyCode::Char('v'), _) => self.overview = !self.overview,
            _ => {}
        }
    }

    /// One line of state for the session log.
    pub fn snapshot(&self) -> String {
        match &self.race {
            Some(r) if self.screen == Screen::Race => {
                let c = &r.cars[r.turn];
                format!(
                    "race {} round {} turn {} ({}) at {:?} v {:?} laps {} moves {} over {} anim {}",
                    r.track.id,
                    r.round,
                    r.turn,
                    c.name,
                    c.pos,
                    c.vel,
                    c.laps,
                    r.moves,
                    r.over,
                    self.anim.is_some()
                )
            }
            _ => format!("screen {:?} overlay {:?} sel {}/{}", self.screen, self.overlay, self.title_sel, self.setup_sel),
        }
    }

    /// Who sits where for drawing: names and colours of the guest's lobby or
    /// the local setup.
    pub fn driver_rows(&self) -> Vec<(String, u8, String)> {
        self.drivers.iter().enumerate().map(|(i, d)| (d.name.clone(), i as u8, d.kind.label())).collect()
    }

    pub fn pick_label(&self) -> String {
        match &self.picks[self.pick] {
            Pick::Builtin(_) => self.preview.name.clone(),
            Pick::File(..) => format!("{} (yours)", self.preview.name),
            Pick::Random(s) => format!("{} (random #{s})", self.preview.name),
        }
    }
}

/// The setup screen's rows: track, laps, crashes, six drivers, start.
pub const SETUP_START: usize = 3 + SLOTS;

pub fn ordinal(n: usize) -> String {
    let s = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{s}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hot_seat_race_runs_to_the_end() {
        let mut app = App::new(Start::Title, Audio::new(true), None, 3);
        app.drivers[0].kind = Kind::Computer(Level::Hard);
        app.drivers[1].kind = Kind::Human;
        app.laps = 1;
        app.start_race();
        assert_eq!(app.screen, Screen::Race);
        let mut guard = 0;
        while app.race.as_ref().is_some_and(|r| !r.over) && guard < 2000 {
            guard += 1;
            if app.my_turn() {
                // the human always takes the first safe option nearest
                // the computer's choice
                let r = app.race.as_ref().unwrap();
                let acc = ai::choose(r, Level::Normal, &mut Rng::new(1));
                app.on_event(Ev::Key(KeyCode::Char((b'0' + race::acc_key(acc)) as char), KeyModifiers::NONE));
            } else {
                app.anim = None;
                app.think_at = Instant::now();
                app.tick();
            }
        }
        assert!(app.race.as_ref().unwrap().over, "race did not end");
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(23), "23rd");
    }
}
