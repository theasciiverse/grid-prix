//! The state folder, `$XDG_STATE_HOME/grid-prix`: the session log, the
//! settings, the best times and the player's own tracks (`tracks/*.txt`).
//! Tests never get one, so they never touch a real save.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn state_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".local/state")))
        .or_else(|| std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from))?;
    let dir = base.join("grid-prix");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn tracks_dir() -> Option<PathBuf> {
    let d = state_dir()?.join("tracks");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

/// `key = value` lines.
#[derive(Default, Clone, Debug)]
pub struct Kv(pub BTreeMap<String, String>);

impl Kv {
    pub fn parse(text: &str) -> Kv {
        let mut m = BTreeMap::new();
        for l in text.lines() {
            let l = l.trim();
            if l.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = l.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Kv(m)
    }
    pub fn text(&self, head: &str) -> String {
        let mut s = format!("# {head}\n");
        for (k, v) in &self.0 {
            s.push_str(&format!("{k} = {v}\n"));
        }
        s
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(|s| s.as_str())
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.0.insert(k.to_string(), v.to_string());
    }
    pub fn load(file: &str) -> Kv {
        state_dir().and_then(|d| std::fs::read_to_string(d.join(file)).ok()).map(|t| Kv::parse(&t)).unwrap_or_default()
    }
    pub fn save(&self, file: &str, head: &str) {
        let Some(d) = state_dir() else { return };
        if let Err(e) = std::fs::write(d.join(file), self.text(head)) {
            log::warn!("could not save {file}: {e}");
        }
    }
}

/// Best race per track and lap count, in turns: "track/laps = 23.41 Name".
pub struct Records(Kv);

impl Records {
    pub fn load() -> Records {
        Records(Kv::load("records.txt"))
    }
    pub fn best(&self, track: &str, laps: u8) -> Option<(f32, String)> {
        let v = self.0.get(&format!("{track}/{laps}"))?;
        let (t, name) = v.split_once(' ').unwrap_or((v, ""));
        Some((t.parse().ok()?, name.to_string()))
    }
    /// True when this is a new best.
    pub fn offer(&mut self, track: &str, laps: u8, time: f32, name: &str) -> bool {
        if self.best(track, laps).is_some_and(|(b, _)| b <= time) {
            return false;
        }
        self.0.set(&format!("{track}/{laps}"), format!("{time:.2} {name}"));
        self.0.save("records.txt", "Grid Prix best races: track/laps = turns driver");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_state_folder_in_tests() {
        assert!(state_dir().is_none());
        let mut r = Records(Kv::default());
        assert!(r.offer("t", 1, 20.5, "A"));
        assert!(!r.offer("t", 1, 21.0, "B"));
        assert!(r.offer("t", 1, 19.0, "C"));
        assert_eq!(r.best("t", 1), Some((19.0, "C".into())));
        let kv = Kv::parse("# x\na = 1\n b=two words \n");
        assert_eq!(kv.get("b"), Some("two words"));
    }
}
