use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::Station;
use crate::theme::{AccentKey, ThemeMode};

/// Everything the app keeps between launches. Small JSON files in the platform's
/// config folder, never in the repository.
pub fn config_dir() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    let home = std::env::var("HOME").unwrap_or_default();
    #[cfg(target_os = "macos")]
    let dir = PathBuf::from(&home).join("Library/Application Support/radiyo");
    #[cfg(target_os = "windows")]
    let dir = windows_roaming().join("radiyo");
    #[cfg(all(unix, not(target_os = "macos")))]
    let dir = PathBuf::from(
        std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config")),
    )
    .join("radiyo");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Decoded station art, one file per URL hash.
pub fn cache_dir() -> PathBuf {
    let dir = config_dir().join("art-cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// `%APPDATA%`, or the profile folder when that variable is missing. The path
/// of the machine that built the app is never used.
#[cfg(target_os = "windows")]
fn windows_roaming() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata);
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join("AppData").join("Roaming");
    }
    std::env::temp_dir()
}

/// The Music folder next to the Windows profile folder.
#[cfg(target_os = "windows")]
fn windows_music() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Music").join("Radiyo")
}

/// Recorded sessions, in the user's Music folder where the OS expects audio.
pub fn recordings_dir() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    let home = std::env::var("HOME").unwrap_or_default();
    #[cfg(target_os = "macos")]
    let dir = PathBuf::from(&home).join("Music/Radiyo");
    #[cfg(target_os = "windows")]
    let dir = windows_music();
    #[cfg(all(unix, not(target_os = "macos")))]
    let dir = PathBuf::from(
        std::env::var("XDG_MUSIC_DIR").unwrap_or_else(|_| format!("{home}/Music")),
    )
    .join("Radiyo");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_json<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let path = config_dir().join(name);
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_json<T: Serialize + ?Sized>(name: &str, value: &T) {
    let path = config_dir().join(name);
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path, text);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub background_playback: bool,
    pub resume_last: bool,
    pub sleep_minutes: u32,
    pub remember_volume: bool,
    pub volume: f32,
    /// macOS only: translucent window with the desktop blurred behind it.
    pub glass: bool,
    /// Fetch station logos. Off keeps the generated covers only.
    pub show_art: bool,
    /// Start a recording when a station starts.
    pub record_sessions: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            background_playback: true,
            resume_last: false,
            sleep_minutes: 30,
            remember_volume: true,
            volume: 0.8,
            glass: true,
            show_art: true,
            record_sessions: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub accent: AccentKey,
    pub theme: ThemeMode,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            accent: AccentKey::Sage,
            theme: ThemeMode::System,
        }
    }
}

/// Appearance is stored as plain strings so an old or hand-edited file cannot
/// take the app down; an unknown value falls back to the default.
#[derive(Serialize, Deserialize)]
struct AppearanceFile {
    accent: String,
    theme: String,
}

pub fn load_prefs() -> Prefs {
    read_json("prefs.json").unwrap_or_default()
}

pub fn save_prefs(prefs: &Prefs) {
    write_json("prefs.json", prefs);
}

pub fn load_appearance() -> Appearance {
    let Some(file) = read_json::<AppearanceFile>("appearance.json") else {
        return Appearance::default();
    };
    let accent = match file.accent.as_str() {
        "lime" => AccentKey::Lime,
        "mint" => AccentKey::Mint,
        "sky" => AccentKey::Sky,
        "violet" => AccentKey::Violet,
        "amber" => AccentKey::Amber,
        "rose" => AccentKey::Rose,
        _ => AccentKey::Sage,
    };
    let theme = match file.theme.as_str() {
        "light" => ThemeMode::Light,
        "dark" => ThemeMode::Dark,
        _ => ThemeMode::System,
    };
    Appearance { accent, theme }
}

pub fn save_appearance(accent: AccentKey, theme: ThemeMode) {
    write_json(
        "appearance.json",
        &AppearanceFile {
            accent: accent_name(accent).into(),
            theme: theme_name(theme).into(),
        },
    );
}

pub fn accent_name(accent: AccentKey) -> &'static str {
    match accent {
        AccentKey::Sage => "sage",
        AccentKey::Lime => "lime",
        AccentKey::Mint => "mint",
        AccentKey::Sky => "sky",
        AccentKey::Violet => "violet",
        AccentKey::Amber => "amber",
        AccentKey::Rose => "rose",
    }
}

pub fn theme_name(theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub station: Station,
    pub played_at: i64,
}

pub fn load_saved() -> Vec<Station> {
    read_json("saved.json").unwrap_or_default()
}

pub fn save_saved(stations: &[Station]) {
    write_json("saved.json", stations);
}

pub fn load_history() -> Vec<HistoryEntry> {
    read_json("history.json").unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) {
    write_json("history.json", entries);
}

pub fn load_last_station() -> Option<Station> {
    read_json("last.json")
}

pub fn save_last_station(station: &Station) {
    write_json("last.json", station);
}

pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn relative_time(then: i64) -> String {
    let delta = (now_seconds() - then).max(0);
    match delta {
        d if d < 120 => "Just now".into(),
        d if d < 3600 => format!("{} min ago", d / 60),
        d if d < 86_400 => format!("{} h ago", d / 3600),
        d if d < 172_800 => "Yesterday".into(),
        d => format!("{} days ago", d / 86_400),
    }
}

/// A file-name safe form of a station name.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "station".to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}
