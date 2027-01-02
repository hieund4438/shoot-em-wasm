//! Preferences, kept in a small file in the user's profile.

use std::{env, fs, path::PathBuf};

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use sim::raid::{ROUNDS, USUAL_ROUNDS};

/// How far the player got in the arena.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Progress {
    pub level: u32,
    pub xp: u32,
}

impl Progress {
    pub const NONE: Self = Self { level: 1, xp: 0 };
}

#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub name: String,
    /// The address joined last.
    pub address: String,
    /// Mouse sensitivity in percent.
    pub sens: u32,
    pub sound: bool,
    pub fullscreen: bool,
    pub arena: Progress,
    /// Length of a bomb-mode match played alone.
    pub rounds: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            sens: 100,
            sound: true,
            fullscreen: false,
            arena: Progress::NONE,
            rounds: USUAL_ROUNDS,
        }
    }
}

fn file() -> Option<PathBuf> {
    let var = |name| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    Some(base?.join("shoot-em-wasm").join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        let text = file().and_then(|f| fs::read_to_string(f).ok());
        let mut s: Self = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        s.sens = s.sens.clamp(SENS.0, SENS.1);
        s.rounds = s.rounds.clamp(*ROUNDS.start(), *ROUNDS.end());
        s
    }

    /// Losing preferences is no reason to bother the player.
    pub fn save(&self) {
        if let (Some(f), Ok(text)) = (file(), serde_json::to_string_pretty(self)) {
            let _ = f.parent().map(fs::create_dir_all);
            let _ = fs::write(f, text);
        }
    }

    pub fn change_sens(&mut self, by: i32) {
        self.sens = self.sens.saturating_add_signed(by).clamp(SENS.0, SENS.1);
    }
}

/// Lowest and highest sensitivity.
const SENS: (u32, u32) = (30, 250);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_files_of_older_versions() {
        let s: Settings = serde_json::from_str(r#"{"sens":150}"#).unwrap();
        assert_eq!(s, Settings { sens: 150, ..Settings::default() });
    }
}
