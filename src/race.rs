//! The rules of the paper game. Every turn a car keeps its velocity and
//! may change it by one square in each direction: nine choices, numbered
//! like a phone keypad turned over (a numeric keypad). Leave the road and
//! you spin out where you left it, stopped, and sit out a turn (or, with
//! the hard rule, you are out). Two cars may never end a move on the same
//! square. First across the line after the last lap wins; finishers in the
//! same round are split by how far through their move they crossed.

use crate::track::{P, Track};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CrashRule {
    /// Stop where you left the road, sit out the next turn.
    #[default]
    SpinOut,
    /// Leave the road and your race is over.
    Wreck,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Car {
    pub name: String,
    pub color: u8,
    pub pos: P,
    pub vel: P,
    /// Net crossings of the line, forwards minus backwards.
    pub laps: i32,
    /// Every square the car has stopped on, start first.
    pub path: Vec<P>,
    pub turns: u32,
    pub skip: u8,
    pub crashes: u32,
    /// The race time in turns, with the fraction of the last one.
    pub finished: Option<f32>,
    pub out: bool,
}

impl Car {
    pub fn racing(&self) -> bool {
        self.finished.is_none() && !self.out
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Legal {
    Ok,
    /// Leaves the road.
    Crash,
    /// Another car is on that square.
    Taken,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opt {
    pub acc: P,
    pub to: P,
    pub legal: Legal,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Event {
    Moved { car: usize },
    SpunOut { car: usize },
    Wrecked { car: usize },
    Sat { car: usize },
    Stuck { car: usize },
    Lap { car: usize, lap: i32 },
    Finished { car: usize, place: usize },
    Over,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Race {
    pub track: Track,
    pub laps: u8,
    pub rule: CrashRule,
    pub cars: Vec<Car>,
    /// Whose move it is.
    pub turn: usize,
    pub round: u32,
    pub over: bool,
    /// Moves applied so far, so a guest can tell a new state from an old one.
    pub moves: u32,
    pub last: Vec<Event>,
}

/// Keypad numbering: 7 8 9 on top is up-left, up, up-right.
pub fn key_acc(digit: u8) -> Option<P> {
    let d = digit as i32;
    if !(1..=9).contains(&d) {
        return None;
    }
    let i = d - 1;
    Some(P::new(i % 3 - 1, 1 - i / 3))
}

pub fn acc_key(a: P) -> u8 {
    ((1 - a.y) * 3 + a.x + 1 + 1) as u8
}

impl Race {
    pub fn new(mut track: Track, laps: u8, rule: CrashRule, drivers: &[(String, u8)]) -> Race {
        if track.dist.is_empty() {
            track.prepare();
        }
        let grid = track.grid();
        let cars = drivers
            .iter()
            .enumerate()
            .map(|(i, (name, color))| {
                let pos = grid[i % grid.len()];
                Car { name: name.clone(), color: *color, pos, vel: P::default(), laps: 0, path: vec![pos], turns: 0, skip: 0, crashes: 0, finished: None, out: false }
            })
            .collect();
        Race { track, laps: laps.max(1), rule, cars, turn: 0, round: 1, over: false, moves: 0, last: Vec::new() }
    }

    /// The nine choices for the car whose turn it is, in keypad order 1..9.
    pub fn options(&self) -> Vec<Opt> {
        self.options_for(self.turn)
    }

    pub fn options_for(&self, i: usize) -> Vec<Opt> {
        let c = &self.cars[i];
        (1..=9)
            .map(|k| {
                let acc = key_acc(k).unwrap();
                let to = c.pos.add(c.vel).add(acc);
                let legal = if self.track.path_clear(c.pos, to).is_some() {
                    Legal::Crash
                } else if to != c.pos && self.taken(to, i) {
                    Legal::Taken
                } else {
                    Legal::Ok
                };
                Opt { acc, to, legal }
            })
            .collect()
    }

    pub fn taken(&self, p: P, except: usize) -> bool {
        self.cars.iter().enumerate().any(|(j, o)| j != except && !o.out && o.pos == p)
    }

    /// Plays the current car's move with this change of velocity.
    pub fn apply(&mut self, acc: P) {
        self.last.clear();
        if self.over {
            return;
        }
        let i = self.turn;
        let opts = self.options_for(i);
        let Some(opt) = opts.iter().find(|o| o.acc == acc).copied() else { return };
        if opt.legal == Legal::Taken {
            // a mistake from a remote or a stale click: ignore it
            if opts.iter().any(|o| o.legal != Legal::Taken) {
                return;
            }
        }
        self.moves += 1;
        let from = self.cars[i].pos;
        let mut to = opt.to;
        let mut crashed = false;
        match opt.legal {
            Legal::Ok => {}
            Legal::Crash => {
                crashed = true;
                let mut stop = self.track.path_clear(from, to).unwrap_or(from);
                if self.taken(stop, i) {
                    stop = from;
                }
                to = stop;
            }
            Legal::Taken => {
                // boxed in on all sides: brake to a stop where you are
                to = from;
                self.last.push(Event::Stuck { car: i });
            }
        }
        let cross = self.track.crossing(from, to);
        let car = &mut self.cars[i];
        car.turns += 1;
        car.pos = to;
        car.path.push(to);
        if crashed {
            car.vel = P::default();
            car.crashes += 1;
            match self.rule {
                CrashRule::SpinOut => {
                    car.skip = 1;
                    self.last.push(Event::SpunOut { car: i });
                }
                CrashRule::Wreck => {
                    car.out = true;
                    self.last.push(Event::Wrecked { car: i });
                }
            }
        } else if opt.legal == Legal::Taken {
            car.vel = P::default();
        } else {
            car.vel = to.sub(from);
            self.last.push(Event::Moved { car: i });
        }
        if let Some((dir, t)) = cross {
            car.laps += dir;
            if dir > 0 && car.laps >= self.laps as i32 {
                car.finished = Some((car.turns - 1) as f32 + t);
                let place = self.cars.iter().filter(|c| c.finished.is_some()).count();
                self.last.push(Event::Finished { car: i, place });
            } else if dir > 0 {
                let lap = car.laps;
                self.last.push(Event::Lap { car: i, lap });
            }
        }
        self.advance();
    }

    /// Passes the turn on, through anyone sitting out.
    fn advance(&mut self) {
        let n = self.cars.len();
        for _ in 0..n * 3 {
            if self.cars.iter().all(|c| !c.racing()) {
                self.over = true;
                self.last.push(Event::Over);
                return;
            }
            self.turn += 1;
            if self.turn >= n {
                self.turn = 0;
                self.round += 1;
                if self.round > 400 {
                    for c in &mut self.cars {
                        if c.racing() {
                            c.out = true;
                        }
                    }
                    continue;
                }
            }
            let c = &mut self.cars[self.turn];
            if !c.racing() {
                continue;
            }
            if c.skip > 0 {
                c.skip -= 1;
                c.turns += 1;
                c.path.push(c.pos);
                self.last.push(Event::Sat { car: self.turn });
                continue;
            }
            return;
        }
    }

    /// Squares still to drive, whole race: for standings and the computer.
    pub fn to_go(&self, c: &Car) -> u64 {
        let laps_left = (self.laps as i32 - c.laps - 1).max(0) as u64;
        laps_left * self.track.lap_len as u64 + self.track.dist(c.pos).min(self.track.lap_len * 2) as u64
    }

    /// Car indexes, best first: finishers by time, then the rest by how
    /// much of the race is left, the wrecked last.
    pub fn standings(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.cars.len()).collect();
        v.sort_by(|&a, &b| {
            let (ca, cb) = (&self.cars[a], &self.cars[b]);
            let key = |c: &Car| (c.finished.is_none(), c.out);
            key(ca).cmp(&key(cb)).then_with(|| match (ca.finished, cb.finished) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                _ => self.to_go(ca).cmp(&self.to_go(cb)),
            })
        });
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::builtin;

    #[test]
    fn keypad_mapping() {
        assert_eq!(key_acc(5), Some(P::new(0, 0)));
        assert_eq!(key_acc(8), Some(P::new(0, -1)));
        assert_eq!(key_acc(1), Some(P::new(-1, 1)));
        assert_eq!(key_acc(9), Some(P::new(1, -1)));
        for k in 1..=9 {
            assert_eq!(acc_key(key_acc(k).unwrap()), k);
        }
    }

    #[test]
    fn crash_spins_out_and_sits_a_turn() {
        let t = builtin()[0].build();
        let names: Vec<(String, u8)> = vec![("A".into(), 0), ("B".into(), 1)];
        let mut r = Race::new(t, 1, CrashRule::SpinOut, &names);
        // drive car A straight at the paper until it leaves the road
        // across the track, away from the other car
        let (a, b) = (r.cars[0].pos, r.cars[1].pos);
        let away = if r.track.line.vertical { P::new(0, if a.y > b.y { 1 } else { -1 }) } else { P::new(if a.x > b.x { 1 } else { -1 }, 0) };
        let mut guard = 0;
        while r.cars[0].crashes == 0 && guard < 40 {
            if r.turn == 0 {
                r.apply(away);
            } else {
                r.apply(P::default());
            }
            guard += 1;
        }
        assert_eq!(r.cars[0].crashes, 1);
        assert_eq!(r.cars[0].vel, P::default());
        assert!(r.track.road(r.cars[0].pos));
        // B moves, A sits out, B moves again
        assert_eq!(r.turn, 1);
        r.apply(P::default());
        assert_eq!(r.turn, 1);
    }
}
