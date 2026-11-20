//! The settings of this computer (`%APPDATA%\Uji-Bridge\settings.json`).
//! The shop data is on the job server, not here.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The job server folder, for example `\\nas\jobs`.
    pub server: String,
    pub dark_mode: bool,
    pub text_scale: f32,
    /// The tab that was open last: "jobs" or "customers".
    pub tab: String,
    /// The printer for Letter sheets (empty: the default printer).
    pub printer_letter: String,
    /// The printer for 4 × 6 labels (the thermal printer).
    pub printer_label: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            server: String::new(),
            dark_mode: true,
            text_scale: 1.0,
            tab: "jobs".into(),
            printer_letter: String::new(),
            printer_label: String::new(),
        }
    }
}

/// The Uji-Bridge folder of the user's configuration folder.
pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("Uji-Bridge"))
}

pub fn load() -> Settings {
    // Tests never read or write the settings of the user.
    if cfg!(test) {
        return Settings::default();
    }
    folder()
        .and_then(|f| std::fs::read_to_string(f.join("settings.json")).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) {
    if cfg!(test) {
        return;
    }
    let Some(f) = folder() else {
        return;
    };
    let _ = std::fs::create_dir_all(&f);
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(f.join("settings.json"), text);
    }
}
