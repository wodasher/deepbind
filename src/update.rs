//! Automatic updates from the GitHub releases of the repository.
//!
//! On start and every few hours (if enabled) Deepbind asks GitHub for the
//! latest release. When its version is newer, the release's executable for
//! this system is downloaded, checked against its SHA-256 and put in place of the running one. On Windows the old file
//! is kept as `<name>.old` and deleted on the next start. The new version
//! runs after a restart.

use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

/// GitHub repository the releases come from.
pub const REPO: &str = "wodasher/deepbind";

/// Time between two automatic checks while Deepbind is open.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);

/// Name of the executable for this system in a release.
pub const ASSET: &str = if cfg!(windows) {
    "deepbind.exe"
} else {
    "deepbind-linux-x86_64"
};

/// Path of the running executable. Remembered from the first call, which
/// has to come before an update: afterwards Linux reports the replaced file.
pub fn exe_path() -> Option<PathBuf> {
    static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE.get_or_init(|| std::env::current_exe().ok()).clone()
}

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
    /// `sha256:<hex>` as published by GitHub.
    pub digest: Option<String>,
}

/// Whether `bytes` are the file GitHub describes. Without a digest, or with
/// an unknown kind, there is nothing to compare.
pub fn matches_digest(bytes: &[u8], digest: Option<&str>) -> bool {
    let Some(expected) = digest.and_then(|d| d.strip_prefix("sha256:")) else {
        return true;
    };
    format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected)
}

/// Reads the GitHub "latest release" JSON. `None` if it has no `asset`.
pub fn parse_latest(json: &[u8], asset: &str) -> Result<Option<Release>, String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("the release has no tag")?;
    let file = v["assets"]
        .as_array()
        .and_then(|assets| assets.iter().find(|a| a["name"].as_str() == Some(asset)));
    Ok(file.and_then(|a| {
        Some(Release {
            version: tag.trim_start_matches(['v', 'V']).to_string(),
            exe_url: a["browser_download_url"].as_str()?.to_string(),
            digest: a["digest"].as_str().map(str::to_string),
        })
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

#[cfg(any(windows, target_os = "linux"))]
pub use platform::{check_and_install, remove_previous};

#[cfg(any(windows, target_os = "linux"))]
mod platform {
    use super::*;
    use crate::platform::http;
    use std::fs;
    use std::path::Path;
    use std::sync::Mutex;

    fn sibling(exe: &Path, suffix: &str) -> PathBuf {
        let mut name = exe.file_name().unwrap_or_default().to_os_string();
        name.push(suffix);
        exe.with_file_name(name)
    }

    /// Deletes the executable replaced by the last update, if any.
    pub fn remove_previous() {
        if let Some(exe) = exe_path() {
            let _ = fs::remove_file(sibling(&exe, ".old"));
            let _ = fs::remove_file(sibling(&exe, ".new"));
        }
    }

    /// Checks GitHub and installs a newer release. Once one is installed,
    /// nothing more happens until the restart.
    pub fn check_and_install() -> Outcome {
        // Also keeps an automatic and a manual check from overlapping.
        static INSTALLED: Mutex<Option<String>> = Mutex::new(None);
        let mut installed = INSTALLED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = &*installed {
            return Outcome::Installed(v.clone());
        }
        match run() {
            Ok(Some(v)) => {
                *installed = Some(v.clone());
                Outcome::Installed(v)
            }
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
        let Some(release) = parse_latest(&json, ASSET)? else {
            return Ok(None);
        };
        if !is_newer(&release.version, env!("CARGO_PKG_VERSION")) {
            return Ok(None);
        }
        let bytes = http::get(&release.exe_url, &[("Accept", "application/octet-stream")])?;
        let magic: &[u8] = if cfg!(windows) { b"MZ" } else { b"\x7fELF" };
        if bytes.len() < 1024 * 1024 || !bytes.starts_with(magic) {
            return Err("the downloaded file is not a Deepbind executable".into());
        }
        if !matches_digest(&bytes, release.digest.as_deref()) {
            return Err("the download is damaged (its SHA-256 is wrong). Try again later.".into());
        }
        install(&bytes)?;
        Ok(Some(release.version))
    }

    /// Puts `bytes` in place of the running executable. Windows allows
    /// renaming a running .exe, not overwriting it.
    fn install(bytes: &[u8]) -> Result<(), String> {
        let exe = exe_path().ok_or("the path of the running program is unknown")?;
        replace(&exe, bytes)
    }

    pub(super) fn replace(exe: &Path, bytes: &[u8]) -> Result<(), String> {
        let new = sibling(exe, ".new");
        let old = sibling(exe, ".old");
        let denied = |e: std::io::Error| {
            format!(
                "could not write next to {} ({e}). Move Deepbind to a folder you can write to, \
                 or download the update from GitHub.",
                exe.display()
            )
        };
        fs::write(&new, bytes).map_err(denied)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).map_err(denied)?;
        }
        let _ = fs::remove_file(&old);
        if !cfg!(windows) {
            // Replaces a running executable in one step.
            return fs::rename(&new, exe).map_err(|e| {
                let _ = fs::remove_file(&new);
                denied(e)
            });
        }
        if let Err(e) = fs::rename(exe, &old) {
            let _ = fs::remove_file(&new);
            return Err(denied(e));
        }
        if let Err(e) = fs::rename(&new, exe) {
            let _ = fs::rename(&old, exe);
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
            {"name":"deepbind-linux-x86_64.tar.gz","browser_download_url":"https://x/tar"},
            {"name":"deepbind-linux-x86_64","browser_download_url":"https://x/linux"},
            {"name":"deepbind.exe","digest":"sha256:ab","browser_download_url":"https://x/exe"}]}"#;
        for (asset, url, digest) in [
            ("deepbind.exe", "https://x/exe", Some("sha256:ab")),
            ("deepbind-linux-x86_64", "https://x/linux", None),
        ] {
            assert_eq!(
                parse_latest(json, asset).unwrap(),
                Some(Release {
                    version: "1.3.0".into(),
                    exe_url: url.into(),
                    digest: digest.map(String::from),
                })
            );
        }
        let no_exe = br#"{"tag_name":"v1.3.0","assets":[]}"#;
        assert_eq!(parse_latest(no_exe, ASSET).unwrap(), None);
        assert!(parse_latest(b"{}", ASSET).is_err());
    }

    #[test]
    fn downloads_are_compared_with_the_published_digest() {
        let abc = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(matches_digest(b"abc", Some(abc)));
        assert!(!matches_digest(b"abd", Some(abc)));
        assert!(!matches_digest(b"abc", Some("sha256:")));
        assert!(matches_digest(b"abc", None));
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn the_executable_is_replaced_in_place() {
        let dir = std::env::temp_dir().join(format!("deepbind-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("deepbind");
        std::fs::write(&exe, b"old").unwrap();
        platform::replace(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&exe).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
