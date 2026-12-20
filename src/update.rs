//! Automatic updates from the GitHub releases of the repository.
//!
//! On start (if enabled) Deepbind asks GitHub for the latest release. When
//! its version is newer, the release's `deepbind.exe` is downloaded and put
//! in place of the running executable, which is kept as `<name>.old` and
//! deleted on the next start. The new version runs after a restart.

/// GitHub repository the releases come from.
pub const REPO: &str = "wodasher/deepbind";

/// `major.minor.patch` of a tag such as `v1.3.0`.
pub fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let mut it = t.split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

/// Whether `tag` is a newer version than `current`.
pub fn is_newer(tag: &str, current: &str) -> bool {
    match (parse_version(tag), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// A release that can be installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub exe_url: String,
}

/// Reads the GitHub "latest release" JSON. `None` if it has no `deepbind.exe`.
pub fn parse_latest(json: &[u8]) -> Result<Option<Release>, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("the release has no tag")?;
    let url = v["assets"].as_array().and_then(|assets| {
        assets
            .iter()
            .find(|a| a["name"].as_str() == Some("deepbind.exe"))
            .and_then(|a| a["browser_download_url"].as_str())
    });
    Ok(url.map(|u| Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        exe_url: u.to_string(),
    }))
}

/// Result of a check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    /// The new version is installed and runs after a restart.
    Installed(String),
    Failed(String),
}

#[cfg(windows)]
pub use platform::{check_and_install, remove_previous};

#[cfg(windows)]
mod platform {
    use super::*;
    use crate::win32::http;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn sibling(exe: &Path, suffix: &str) -> PathBuf {
        let mut name = exe.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        exe.with_file_name(name)
    }

    /// Deletes the executable replaced by the last update, if any.
    pub fn remove_previous() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = fs::remove_file(sibling(&exe, ".old"));
            let _ = fs::remove_file(sibling(&exe, ".new"));
        }
    }

    /// Checks GitHub and installs a newer release.
    pub fn check_and_install() -> Outcome {
        match run() {
            Ok(Some(v)) => Outcome::Installed(v),
            Ok(None) => Outcome::UpToDate,
            Err(e) => Outcome::Failed(e),
        }
    }

    fn run() -> Result<Option<String>, String> {
        let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
        let json = http::get(
            &api,
            &[
                ("Accept", "application/vnd.github+json"),
                ("X-GitHub-Api-Version", "2022-11-28"),
            ],
        )?;
        let Some(release) = parse_latest(&json)? else {
            return Ok(None);
        };
        if !is_newer(&release.version, env!("CARGO_PKG_VERSION")) {
            return Ok(None);
        }
        let bytes = http::get(&release.exe_url, &[("Accept", "application/octet-stream")])?;
        if bytes.len() < 1024 * 1024 || !bytes.starts_with(b"MZ") {
            return Err("the downloaded file is not a Windows executable".into());
        }
        install(&bytes)?;
        Ok(Some(release.version))
    }

    /// Puts `bytes` in place of the running executable. Windows allows
    /// renaming a running .exe, not overwriting it.
    fn install(bytes: &[u8]) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let new = sibling(&exe, ".new");
        let old = sibling(&exe, ".old");
        let denied = |e: std::io::Error| {
            format!(
                "could not write next to {} ({e}). Move Deepbind to a folder you can write to, \
                 or download the update from GitHub.",
                exe.display()
            )
        };
        fs::write(&new, bytes).map_err(denied)?;
        let _ = fs::remove_file(&old);
        if let Err(e) = fs::rename(&exe, &old) {
            let _ = fs::remove_file(&new);
            return Err(denied(e));
        }
        if let Err(e) = fs::rename(&new, &exe) {
            let _ = fs::rename(&old, &exe);
            let _ = fs::remove_file(&new);
            return Err(denied(e));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("v1.3.0"), Some((1, 3, 0)));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("1.3.0", "1.2.6"));
        assert!(!is_newer("v1.2.6", "1.2.6"));
        assert!(!is_newer("v1.2.5", "1.2.6"));
        assert!(!is_newer("nightly", "1.2.6"));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn latest_release_json_is_read() {
        let json = br#"{"tag_name":"v1.3.0","assets":[
            {"name":"deepbind.ico","browser_download_url":"https://x/ico"},
            {"name":"deepbind.exe","browser_download_url":"https://x/exe"}]}"#;
        assert_eq!(
            parse_latest(json).unwrap(),
            Some(Release {
                version: "1.3.0".into(),
                exe_url: "https://x/exe".into()
            })
        );
        let no_exe = br#"{"tag_name":"v1.3.0","assets":[]}"#;
        assert_eq!(parse_latest(no_exe).unwrap(), None);
        assert!(parse_latest(b"{}").is_err());
    }
}
