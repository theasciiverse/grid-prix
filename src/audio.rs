//! All sound is made here in code; Grid Prix ships no audio files.
//!
//! One-shot effects are rendered once at start-up: an engine burst per
//! move that climbs with speed, a skid and thump for spinning out, a bell
//! for a lap and a little fanfare at the flag. tspace's layout.
//!
//! Without an audio device, or with `--mute`, every call does nothing.

use rodio::buffer::SamplesBuffer;
use rodio::{MixerDeviceSink, Source};
use std::f32::consts::TAU;
use std::num::NonZero;

const SR: u32 = 44_100;
const SRF: f32 = SR as f32;
/// Engine bursts, one per speed from 0 to 7 and up.
const GEARS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Engine(u8),
    SpinOut,
    Lap,
    Flag,
    Select,
    YourTurn,
}

pub struct Audio {
    // the sink must outlive everything playing on its mixer
    sink: Option<MixerDeviceSink>,
    engine: Vec<SamplesBuffer>,
    other: Vec<SamplesBuffer>,
    pub muted: bool,
}

impl Audio {
    pub fn new(muted: bool) -> Audio {
        let sink = if muted || cfg!(test) {
            None
        } else {
            match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut s) => {
                    s.log_on_drop(false);
                    Some(s)
                }
                Err(e) => {
                    log::warn!("no audio: {e}");
                    None
                }
            }
        };
        let (engine, other) = if sink.is_some() {
            ((0..GEARS).map(|g| buffer(engine(g as f32))).collect(), OTHER.iter().map(|&s| buffer(render(s))).collect())
        } else {
            (Vec::new(), Vec::new())
        };
        Audio { sink, engine, other, muted }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn play(&mut self, sfx: Sfx) {
        if self.muted {
            return;
        }
        let Some(sink) = &self.sink else { return };
        let b = match sfx {
            Sfx::Engine(g) => self.engine[(g as usize).min(GEARS - 1)].clone(),
            s => self.other[OTHER.iter().position(|&o| o == s).unwrap_or(0)].clone(),
        };
        sink.mixer().add(b.amplify(0.8));
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }
}

const OTHER: [Sfx; 5] = [Sfx::SpinOut, Sfx::Lap, Sfx::Flag, Sfx::Select, Sfx::YourTurn];

fn buffer(samples: Vec<f32>) -> SamplesBuffer {
    SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(SR).unwrap(), samples)
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

fn tri(ph: f32) -> f32 {
    let p = ph - ph.floor();
    4.0 * (p - 0.5).abs() - 1.0
}

fn square(ph: f32) -> f32 {
    if ph - ph.floor() < 0.5 { 1.0 } else { -1.0 }
}

fn synth(dur: f32, mut f: impl FnMut(f32, &mut Noise) -> f32) -> Vec<f32> {
    let mut n = Noise(0x1234_5678);
    (0..(dur * SRF) as usize).map(|i| f(i as f32 / SRF, &mut n)).collect()
}

fn tune(notes: &[(f32, f32)], gain: f32, wave: fn(f32) -> f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut ph = 0.0f32;
    for &(n, d) in notes {
        let len = (d * SRF) as usize;
        for i in 0..len {
            let t = i as f32 / SRF;
            if n <= 0.0 {
                out.push(0.0);
                continue;
            }
            ph += midi(n) / SRF;
            let env = (t / 0.01).min(1.0) * ((d - t) / 0.03).clamp(0.0, 1.0);
            out.push(wave(ph) * env * gain);
        }
    }
    out
}

/// A rising engine note: a buzzy low tone and a little rumble, higher and
/// longer the faster the car goes.
fn engine(gear: f32) -> Vec<f32> {
    let dur = 0.22 + gear * 0.03;
    let (f0, f1) = (55.0 + gear * 9.0, 85.0 + gear * 22.0);
    let (mut ph, mut lp) = (0.0f32, 0.0f32);
    synth(dur, |t, n| {
        let k = t / dur;
        ph += (f0 + (f1 - f0) * k.sqrt()) / SRF;
        lp += (n.next() - lp) * 0.08;
        let env = (t / 0.02).min(1.0) * (1.0 - k).powf(1.5);
        ((square(ph) * 0.35 + tri(ph * 2.0) * 0.25 + lp * 0.5) * env * 0.4).clamp(-1.0, 1.0)
    })
}

fn render(s: Sfx) -> Vec<f32> {
    match s {
        // tyres scrub, then a soft thump
        Sfx::SpinOut => {
            let (mut ph, mut lp) = (0.0f32, 0.0f32);
            synth(0.7, |t, n| {
                lp += (n.next() - lp) * 0.5;
                let skid = if t < 0.45 { (TAU * (900.0 + 300.0 * (t * 40.0).sin()) * t).sin() * 0.25 + lp * 0.25 } else { 0.0 };
                ph += 60.0 / SRF;
                let thump = if t > 0.42 { (ph * TAU).sin() * (-(t - 0.42) * 14.0).exp() * 0.7 } else { 0.0 };
                ((skid * (1.0 - t / 0.45).max(0.0)) + thump).clamp(-1.0, 1.0) * 0.7
            })
        }
        Sfx::Lap => tune(&[(79.0, 0.08), (84.0, 0.16)], 0.2, tri),
        Sfx::Flag => tune(&[(72.0, 0.1), (76.0, 0.1), (79.0, 0.1), (84.0, 0.2), (79.0, 0.1), (84.0, 0.45)], 0.2, square),
        Sfx::Select => tune(&[(81.0, 0.035)], 0.15, tri),
        Sfx::YourTurn => tune(&[(76.0, 0.06), (0.0, 0.03), (81.0, 0.08)], 0.12, tri),
        Sfx::Engine(g) => engine(g as f32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_render_and_stay_in_range() {
        for s in OTHER {
            let v = render(s);
            assert!(!v.is_empty() && v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?}");
        }
        for g in 0..GEARS {
            assert!(engine(g as f32).iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        }
        assert!(!Audio::new(false).available());
    }
}
