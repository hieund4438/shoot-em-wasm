//! Preferences and progress, kept in this browser only.

use leptos::prelude::window;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Arena progress between visits.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Saved {
    pub level: u32,
    pub xp: u32,
}

impl Default for Saved {
    fn default() -> Self {
        Self { level: 1, xp: 0 }
    }
}

pub fn get<T: DeserializeOwned>(key: &str, default: T) -> T {
    let text = window().local_storage().ok().flatten().and_then(|s| s.get_item(&format!("timeloop.{key}")).ok().flatten());
    text.and_then(|t| serde_json::from_str::<Option<T>>(&t).ok().flatten()).unwrap_or(default)
}

pub fn set<T: Serialize>(key: &str, value: T) {
    if let (Ok(Some(s)), Ok(text)) = (window().local_storage(), serde_json::to_string(&value)) {
        let _ = s.set_item(&format!("timeloop.{key}"), &text);
    }
}
