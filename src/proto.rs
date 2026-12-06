//! Wire messages between a Grid Prix host and its guests.
//!
//! The host keeps the only race. A guest drives one seat: it sees the
//! lobby while the host sets up, then gets the whole race after every
//! move (small: a track and a few dozen squares per car) and sends its
//! move when its turn comes. Encoding is postcard inside u32-length-prefixed
//! frames, as in Panzer, Tetrix and tspace.

use crate::race::Race;
use crate::track::P;
use serde::{Deserialize, Serialize};

/// Bumped on any incompatible change; the host turns away other versions.
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seat {
    pub name: String,
    pub color: u8,
    /// What the seat is, as shown: "you", "host", "computer (hard)", ...
    pub what: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Msg {
    /// A guest's first message.
    Hello { name: String, version: u32 },
    Reject { reason: String },
    /// Which seat is the guest's.
    Welcome { seat: u8 },
    Lobby { track: String, laps: u8, seats: Vec<Seat> },
    /// The race as it stands; `seat` is the guest's car index.
    Race { race: Race, seat: u8 },
    /// A guest's move: the change of velocity, for move number `moves`.
    Move { acc: P, moves: u32 },
    /// Keeps a quiet connection from timing out.
    Ping,
}

pub fn encode(m: &Msg) -> Vec<u8> {
    postcard::to_allocvec(m).expect("postcard encoding of an owned message cannot fail")
}

pub fn decode(b: &[u8]) -> Option<Msg> {
    postcard::from_bytes(b).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::CrashRule;
    use crate::track::builtin;

    #[test]
    fn race_round_trip() {
        let t = builtin()[3].build();
        let names: Vec<(String, u8)> = (0..6).map(|k| (format!("car {k}"), k as u8)).collect();
        let r = Race::new(t, 2, CrashRule::SpinOut, &names);
        let bytes = encode(&Msg::Race { race: r.clone(), seat: 2 });
        assert!(bytes.len() < 8000, "{} bytes", bytes.len());
        match decode(&bytes) {
            Some(Msg::Race { race, seat }) => {
                assert_eq!(seat, 2);
                assert_eq!(race.track.cells, r.track.cells);
                assert_eq!(race.cars.len(), 6);
            }
            other => panic!("decoded {other:?}"),
        }
        assert!(decode(&[0xff, 0xff]).is_none());
    }
}
