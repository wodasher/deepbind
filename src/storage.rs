//! Persistent configuration in `%LOCALAPPDATA%\Deepbind\config.json`
//! (Windows) or `~/.config/deepbind/config.json` (Linux).
//!
//! Saving is atomic: the new content is written to a temporary file, flushed
//! to disk and renamed over `config.json`; the previous version is kept as
//! `config.json.bak`. A damaged file is renamed to
//! `config.corrupt-<unix time>.json` and the backup (or the defaults) is
//! loaded instead. The master switch ("Enable macros") is never stored.

use crate::profile::{self, GlobalHotkeys, Profile, MAX_PROFILES};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CONFIG_FORMAT: &str = "deepbind-config";
pub const CONFIG_VERSION: u32 = 1;
pub const ZOOM_MIN: f32 = 0.8;
pub const ZOOM_MAX: f32 = 1.6;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub active_profile: u64,
    pub hotkeys: GlobalHotkeys,
    /// The first-start explanation was acknowledged.
    pub first_run_done: bool,
    pub minimize_to_tray: bool,
    /// Interface zoom on top of the system display scale.
    pub zoom: f32,
    /// List every visible window in the window picker, not only Roblox.
    pub show_all_windows: bool,
    /// Check GitHub for a newer release on start and install it.
    pub auto_update: bool,
    /// Select the Roblox window by itself when one appears, and enable
    /// macros at that moment.
    pub auto_roblox: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            active_profile: 0,
            hotkeys: GlobalHotkeys::default(),
            first_run_done: false,
            minimize_to_tray: true,
            zoom: 1.0,
            show_all_windows: false,
            auto_update: true,
            auto_roblox: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        let profiles = profile::default_profiles();
        Config {
            format: CONFIG_FORMAT.to_string(),
            version: CONFIG_VERSION,
            settings: Settings {
                active_profile: profiles[0].id,
                ..Settings::default()
            },
            profiles,
        }
    }
}

impl Config {
    pub fn active(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.settings.active_profile)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut Profile {
        let id = self.settings.active_profile;
        let i = self.profiles.iter().position(|p| p.id == id).unwrap_or(0);
        &mut self.profiles[i]
    }

    /// Repairs settings and profiles. Returns notes about every change.
    pub fn sanitize(&mut self) -> Vec<String> {
        let mut notes = Vec::new();
        self.format = CONFIG_FORMAT.to_string();
        self.version = CONFIG_VERSION;
        if self.profiles.is_empty() {
            self.profiles = profile::default_profiles();
            notes.push("No profiles were found; the default profiles were created.".to_string());
        }
        if self.profiles.len() > MAX_PROFILES {
            self.profiles.truncate(MAX_PROFILES);
            notes.push(format!("Only the first {MAX_PROFILES} profiles were kept."));
        }
        let s = &mut self.settings;
        if !s.zoom.is_finite() {
            s.zoom = 1.0;
        }
        s.zoom = s.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        let hk = s.hotkeys;
        let globals_ok = profile::check_global_hotkey(hk.pause, hk.emergency, &[]).is_ok()
            && profile::check_global_hotkey(hk.emergency, hk.pause, &[]).is_ok();
        if !globals_ok {
            s.hotkeys = GlobalHotkeys::default();
            notes.push(
                "The pause / emergency hotkeys were invalid and were reset to F8 / F12."
                    .to_string(),
            );
        }
        let globals = self.settings.hotkeys;
        let mut ids = std::collections::HashSet::new();
        for p in &mut self.profiles {
            if p.id == 0 || !ids.insert(p.id) {
                p.id = profile::new_id();
                ids.insert(p.id);
            }
            notes.extend(profile::upgrade_templates(p));
            notes.extend(profile::sanitize_profile(p, &globals));
        }
        if !self
            .profiles
            .iter()
            .any(|p| p.id == self.settings.active_profile)
        {
            self.settings.active_profile = self.profiles[0].id;
        }
        notes
    }
}

/// `%LOCALAPPDATA%\Deepbind`, or `$XDG_CONFIG_HOME/deepbind` on Linux.
pub fn default_dir() -> PathBuf {
    // Optional override, e.g. for a portable copy or for testing.
    if let Some(dir) = std::env::var_os("DEEPBIND_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    platform_dir()
}

#[cfg(not(windows))]
fn platform_dir() -> PathBuf {
    // Relative XDG paths are invalid and must be ignored.
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|h| h.join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("deepbind")
}

#[cfg(windows)]
fn platform_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("Deepbind")
}

pub fn config_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub fn backup_path(dir: &Path) -> PathBuf {
    dir.join("config.json.bak")
}

#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    /// Messages for the user (recovery, repairs).
    pub notices: Vec<String>,
    /// No configuration existed (first start).
    pub first_start: bool,
}

fn parse(bytes: &[u8]) -> Result<Config, String> {
    let cfg: Config = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if !cfg.format.is_empty() && cfg.format != CONFIG_FORMAT {
        return Err(format!("unknown format \"{}\"", cfg.format));
    }
    if cfg.version > CONFIG_VERSION {
        return Err(format!(
            "created by a newer version (format {})",
            cfg.version
        ));
    }
    Ok(cfg)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Loads the configuration, recovering from a damaged file.
pub fn load(dir: &Path) -> Loaded {
    let path = config_path(dir);
    let mut notices = Vec::new();
    let mut first_start = false;
    let loaded = match fs::read(&path) {
        Ok(bytes) => match parse(&bytes) {
            Ok(cfg) => Some(cfg),
            Err(e) => {
                let mut kept = dir.join(format!("config.corrupt-{}.json", unix_now()));
                let mut n = 1;
                while kept.exists() {
                    kept = dir.join(format!("config.corrupt-{}-{n}.json", unix_now()));
                    n += 1;
                }
                let moved = fs::rename(&path, &kept).is_ok();
                let where_ = if moved {
                    format!("It was kept as {}.", kept.display())
                } else {
                    "It could not be renamed.".to_string()
                };
                match fs::read(backup_path(dir)).ok().and_then(|b| parse(&b).ok()) {
                    Some(cfg) => {
                        notices.push(format!(
                            "config.json was damaged ({e}). The last backup was restored. {where_}"
                        ));
                        Some(cfg)
                    }
                    None => {
                        notices.push(format!(
                            "config.json was damaged ({e}) and no usable backup exists. Default profiles were created. {where_}"
                        ));
                        None
                    }
                }
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            first_start = true;
            None
        }
        Err(e) => {
            notices.push(format!(
                "config.json could not be read ({e}). Default profiles are used for this session."
            ));
            None
        }
    };
    let mut config = loaded.unwrap_or_default();
    notices.extend(config.sanitize());
    Loaded {
        config,
        notices,
        first_start,
    }
}

/// Saves atomically (temporary file + flush + rename), keeping the previous
/// version as `config.json.bak`.
pub fn save(dir: &Path, config: &Config) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(config).map_err(io::Error::other)?;
    let tmp = dir.join("config.json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
    }
    let path = config_path(dir);
    if path.exists() {
        // Best effort: the backup is only a fallback.
        let _ = fs::copy(&path, backup_path(dir));
    }
    fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Input, Key};

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "deepbind-test-{name}-{}-{}",
            std::process::id(),
            unix_now()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn first_start_creates_defaults() {
        let d = temp_dir("first");
        let l = load(&d);
        assert!(l.first_start);
        assert!(l.notices.is_empty(), "{:?}", l.notices);
        assert_eq!(l.config.profiles.len(), 2);
        assert_eq!(l.config.active().name, "PvP");
        assert!(!l.config.settings.first_run_done);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn save_and_load_round_trip() {
        let d = temp_dir("roundtrip");
        let mut c = Config::default();
        c.settings.first_run_done = true;
        c.settings.zoom = 1.25;
        c.profiles[1].binds.dodge = Some(Input::Key(Key::E));
        c.profiles[1].macros[0].enabled = true;
        c.settings.active_profile = c.profiles[1].id;
        save(&d, &c).unwrap();
        save(&d, &c).unwrap();
        assert!(backup_path(&d).exists());
        assert!(!d.join("config.json.tmp").exists());
        let l = load(&d);
        assert!(!l.first_start);
        assert!(l.notices.is_empty(), "{:?}", l.notices);
        assert_eq!(l.config, c);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn damaged_file_is_kept_and_backup_restored() {
        let d = temp_dir("corrupt");
        let mut c = Config::default();
        c.settings.first_run_done = true;
        save(&d, &c).unwrap();
        save(&d, &c).unwrap(); // creates the backup
        fs::write(config_path(&d), b"{ this is not json").unwrap();
        let l = load(&d);
        assert_eq!(l.config, c);
        assert!(
            l.notices[0].contains("backup was restored"),
            "{:?}",
            l.notices
        );
        let kept: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("config.corrupt-")
            })
            .collect();
        assert_eq!(kept.len(), 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn damaged_file_without_backup_falls_back_to_defaults() {
        let d = temp_dir("corrupt-nobak");
        fs::write(config_path(&d), b"[]").unwrap();
        let l = load(&d);
        assert_eq!(l.config.profiles.len(), 2);
        assert!(l.notices[0].contains("no usable backup"), "{:?}", l.notices);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_settings_are_repaired() {
        let mut c = Config::default();
        c.settings.zoom = 9.0;
        c.settings.hotkeys.pause = c.settings.hotkeys.emergency;
        c.settings.active_profile = 999_999;
        let notes = c.sanitize();
        assert_eq!(c.settings.zoom, ZOOM_MAX);
        assert_eq!(c.settings.hotkeys, GlobalHotkeys::default());
        assert_eq!(c.settings.active_profile, c.profiles[0].id);
        assert!(!notes.is_empty());
    }
}
