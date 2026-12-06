//! Keys, mouse clicks and the gamepad, as one stream of events.
//!
//! Grid Prix is turn-based, so every input is an edge: a gamepad button
//! simply becomes the key it stands for (d-pad as arrows, A Enter, B and
//! Start Esc, Y Tab for the view, X `h` for help). Only pads in SDL's
//! controller database count (gilrs also reports tablets and 3D mice);
//! `GRIDPRIX_ANY_PAD=1` accepts everything.

use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Key(KeyCode, KeyModifiers),
    Click(u16, u16),
    Paste(String),
}

#[cfg(feature = "gamepad")]
fn usable_pad(p: &gilrs::Gamepad) -> bool {
    p.mapping_source() == gilrs::MappingSource::SdlMappings || std::env::var("GRIDPRIX_ANY_PAD").is_ok_and(|v| v == "1")
}

pub struct Input {
    #[cfg(feature = "gamepad")]
    gilrs: Option<gilrs::Gilrs>,
    pub pad_name: Option<String>,
    /// The stick's last direction, so a held stick moves once.
    #[cfg(feature = "gamepad")]
    stick: (i8, i8),
}

impl Input {
    pub fn new() -> Input {
        Input {
            #[cfg(feature = "gamepad")]
            gilrs: None,
            pad_name: None,
            #[cfg(feature = "gamepad")]
            stick: (0, 0),
        }
    }

    pub fn open_pad(&mut self) {
        #[cfg(feature = "gamepad")]
        match gilrs::Gilrs::new() {
            Ok(g) => {
                let all: Vec<_> = g.gamepads().map(|(_, p)| (p.name().to_string(), usable_pad(&p))).collect();
                log::info!("gamepads (name, used): {all:?}");
                self.pad_name = all.into_iter().find(|(_, u)| *u).map(|(n, _)| n);
                self.gilrs = Some(g);
            }
            Err(e) => log::warn!("gamepad support unavailable: {e}"),
        }
    }

    /// Gamepad events since the last call, as keys.
    pub fn poll_pad(&mut self, out: &mut Vec<Ev>) {
        #[cfg(feature = "gamepad")]
        {
            use gilrs::{Axis, Button, EventType};
            let Some(g) = &mut self.gilrs else { return };
            while let Some(ev) = g.next_event() {
                let pad = g.gamepad(ev.id);
                if !usable_pad(&pad) {
                    continue;
                }
                let key = |c: KeyCode| Some(Ev::Key(c, KeyModifiers::NONE));
                let e = match ev.event {
                    EventType::Connected => {
                        self.pad_name = Some(pad.name().to_string());
                        log::info!("gamepad connected: {}", pad.name());
                        None
                    }
                    EventType::ButtonPressed(b, _) => {
                        log::debug!("pad {b:?}");
                        match b {
                            Button::DPadUp => key(KeyCode::Up),
                            Button::DPadDown => key(KeyCode::Down),
                            Button::DPadLeft => key(KeyCode::Left),
                            Button::DPadRight => key(KeyCode::Right),
                            Button::South => key(KeyCode::Enter),
                            Button::East | Button::Start => key(KeyCode::Esc),
                            Button::North => key(KeyCode::Tab),
                            Button::West | Button::Select => key(KeyCode::Char('h')),
                            _ => None,
                        }
                    }
                    EventType::AxisChanged(Axis::LeftStickX | Axis::LeftStickY, _, _) => {
                        let x = pad.value(Axis::LeftStickX);
                        let y = pad.value(Axis::LeftStickY);
                        let q = |v: f32| if v > 0.6 { 1 } else if v < -0.6 { -1 } else { 0 };
                        let now = (q(x), q(-y));
                        let was = self.stick;
                        self.stick = now;
                        if now.0 != was.0 && now.0 != 0 {
                            key(if now.0 > 0 { KeyCode::Right } else { KeyCode::Left })
                        } else if now.1 != was.1 && now.1 != 0 {
                            key(if now.1 > 0 { KeyCode::Down } else { KeyCode::Up })
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                out.extend(e);
            }
        }
        #[cfg(not(feature = "gamepad"))]
        let _ = out;
    }

    pub fn from_terminal(&self, e: Event) -> Option<Ev> {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                log::debug!("key {:?} {:?}", k.code, k.modifiers);
                Some(Ev::Key(k.code, k.modifiers))
            }
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                log::debug!("click {},{}", m.column, m.row);
                Some(Ev::Click(m.column, m.row))
            }
            Event::Paste(s) => Some(Ev::Paste(s)),
            Event::Resize(w, h) => {
                log::info!("resize {w}x{h}");
                None
            }
            _ => None,
        }
    }
}
