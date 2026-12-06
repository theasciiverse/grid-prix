//! Grid Prix: vector racing on graph paper.

mod ai;
mod app;
mod audio;
mod input;
mod lan;
mod net;
mod proto;
mod race;
mod store;
mod track;
mod tracks;
mod ui;

use app::{App, Start};
use ratatui::crossterm::event::{self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture};
use ratatui::crossterm::execute;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

const FRAME: Duration = Duration::from_millis(16);
const SNAPSHOT_EVERY: Duration = Duration::from_secs(1);

const HELP: &str = "grid-prix [options]

Vector racing on graph paper for one to six drivers: at one keyboard,
against computer drivers, or over the local network.
In the game, H shows how to race.

  --race            straight to the start line with the last setup
  --demo            watch six computer drivers race (any key ends it)
  --host            host a race (LAN players find it; Tab shows a ticket)
  --join            look for races on the local network
  --join TICKET     join a host by its invite ticket (works across the internet)
  --track FILE      race on a track from a text file (see the README)
  --check FILE      check a track file and say what is wrong with it
  --seed N          start the random track and the demo from seed N
  --mute            no sound
  --version

Settings, best times, your tracks (tracks/*.txt) and the session log are
in $XDG_STATE_HOME/grid-prix (~/.local/state/grid-prix); log level from
GRIDPRIX_LOG (default info).";

/// Session log in the state folder; the terminal is the game's.
fn init_logging() -> Option<PathBuf> {
    let path = store::state_dir()?.join("session.log");
    let file = std::fs::File::create(&path).ok()?;
    env_logger::Builder::new()
        .filter_level(log::LevelFilter::Info)
        .parse_env("GRIDPRIX_LOG")
        .target(env_logger::Target::Pipe(Box::new(file)))
        .format(|buf, rec| writeln!(buf, "{} {:<5} {}", buf.timestamp_millis(), rec.level(), rec.args()))
        .init();
    Some(path)
}

struct Args {
    start: Start,
    mute: bool,
    ticket: Option<String>,
    track: Option<track::Track>,
    seed: Option<u64>,
}

fn load_track(path: &str) -> Result<track::Track, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let id = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "custom".into());
    track::Track::parse(&id, &text).map_err(|e| format!("{path}: {e}"))
}

fn parse_args() -> Result<Option<Args>, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args { start: Start::Title, mute: false, ticket: None, track: None, seed: None };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" => {
                println!("{}", app::version_string());
                return Ok(None);
            }
            "--race" => a.start = Start::Race,
            "--demo" => a.start = Start::Demo,
            "--host" => a.start = Start::Host,
            "--mute" => a.mute = true,
            "--join" => match args.get(i + 1).filter(|v| !v.starts_with("--")) {
                Some(t) => {
                    net::decode_ticket(t)?;
                    a.ticket = Some(t.clone());
                    a.start = Start::Join;
                    i += 1;
                }
                None => a.start = Start::Browse,
            },
            "--seed" => {
                let v = args.get(i + 1).ok_or("--seed needs a number")?;
                a.seed = Some(v.parse().map_err(|_| format!("--seed {v}: not a number"))?);
                i += 1;
            }
            "--track" => {
                let p = args.get(i + 1).ok_or("--track needs a file")?;
                a.track = Some(load_track(p)?);
                a.start = Start::Race;
                i += 1;
            }
            "--check" => {
                let p = args.get(i + 1).ok_or("--check needs a file")?;
                let t = load_track(p)?;
                println!("{}: \"{}\", {} squares a lap, {} laps: ready to race", p, t.name, t.lap_len, t.laps);
                return Ok(None);
            }
            other => return Err(format!("unknown option {other} (try --help)")),
        }
        i += 1;
    }
    Ok(Some(a))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("grid-prix: {e}");
            return ExitCode::from(2);
        }
    };
    let log_path = init_logging();
    log::info!("{} starting", app::version_string());
    // open audio before the alternate screen, so any ALSA chatter lands above it
    let audio = audio::Audio::new(args.mute);
    log::info!("audio available {} muted {}", audio.available(), audio.muted);
    let seed = args.seed.unwrap_or_else(|| SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let mut input = input::Input::new();
    input.open_pad();
    let mut app = if let Some(t) = args.track {
        let mut a = App::new(Start::Title, audio, None, seed);
        a.picks.push(app::Pick::File(t.id.clone(), Box::new(t)));
        a.pick = a.picks.len() - 1;
        a.refresh_preview();
        a.start_race();
        a
    } else {
        App::new(args.start, audio, args.ticket, seed)
    };
    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture);
    let result = run(&mut terminal, &mut app, &mut input);
    let _ = execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture);
    ratatui::restore();
    app.save_settings();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            eprintln!("grid-prix: {e}");
            if let Some(p) = log_path {
                eprintln!("session log: {}", p.display());
            }
            ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App, input: &mut input::Input) -> io::Result<()> {
    let mut snapshot = Instant::now();
    let mut evs = Vec::new();
    loop {
        let start = Instant::now();
        input.poll_pad(&mut evs);
        while event::poll(Duration::ZERO)? {
            if let Some(e) = input.from_terminal(event::read()?) {
                evs.push(e);
            }
        }
        for e in evs.drain(..) {
            app.on_event(e);
        }
        app.tick();
        if app.exit {
            log::info!("quit");
            return Ok(());
        }
        terminal.draw(|f| ui::draw(f, app))?;
        if snapshot.elapsed() >= SNAPSHOT_EVERY {
            snapshot = Instant::now();
            log::debug!("snapshot {}", app.snapshot());
        }
        let spent = start.elapsed();
        if spent < FRAME {
            let _ = event::poll(FRAME - spent)?;
        }
    }
}
