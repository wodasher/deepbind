//! One-time permission setup (`deepbind --setup-input`, as root): a udev
//! rule that lets the logged-in user read keyboards and mice and use
//! `/dev/uinput`.

use std::ffi::CStr;
use std::path::PathBuf;
use std::process::Command;

pub const SETUP_ARG: &str = "--setup-input";

const RULE: &str = include_str!("../../packaging/linux/70-deepbind.rules");
const RULE_PATH: &str = "/etc/udev/rules.d/70-deepbind.rules";
const MODULE_PATH: &str = "/etc/modules-load.d/deepbind.conf";

fn step(program: &str, args: &[&str]) -> bool {
    match Command::new(program).args(args).status() {
        Ok(s) if s.success() => true,
        Ok(s) => {
            eprintln!("{program} {}: {s}", args.join(" "));
            false
        }
        Err(e) => {
            eprintln!("{program}: {e}");
            false
        }
    }
}

fn write(path: &str, text: &str) -> std::io::Result<()> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

/// Installs the rule and applies it to the connected devices. Returns the
/// process exit code.
pub fn run() -> i32 {
    // SAFETY: trivial query.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("This needs administrator rights. Run: {}", command());
        return 1;
    }
    for (path, text) in [(RULE_PATH, RULE), (MODULE_PATH, "uinput\n")] {
        if let Err(e) = write(path, text) {
            eprintln!("Could not write {path}: {e}");
            return 1;
        }
        println!("Wrote {path}");
    }
    // Fails when uinput is built into the kernel, which is fine.
    let _ = Command::new("modprobe").args(["-q", "uinput"]).status();
    let applied = step("udevadm", &["control", "--reload"])
        & step(
            "udevadm",
            &["trigger", "--action=change", "--subsystem-match=input"],
        )
        & step(
            "udevadm",
            &["trigger", "--action=change", "--sysname-match=uinput"],
        );
    if applied {
        println!("Done. Deepbind can use the keyboard and mouse now.");
    } else {
        println!("The rule is installed. Restart the computer to apply it.");
    }
    0
}

/// System libraries the interface loads when it starts, all part of a normal
/// desktop. Returns a message if one is missing.
pub fn missing_libraries() -> Option<String> {
    const LIBRARIES: [&CStr; 6] = [
        c"libX11.so.6",
        c"libX11-xcb.so.1",
        c"libXcursor.so.1",
        c"libXi.so.6",
        c"libxkbcommon.so.0",
        c"libxkbcommon-x11.so.0",
    ];
    let missing: Vec<_> = LIBRARIES
        .iter()
        // SAFETY: valid C string; the library is loaded again later anyway.
        .filter(|l| unsafe { libc::dlopen(l.as_ptr(), libc::RTLD_LAZY) }.is_null())
        .map(|l| l.to_string_lossy())
        .collect();
    (!missing.is_empty()).then(|| {
        format!(
            "System libraries are missing: {}.\n\nInstall them with your package manager, for \
             example on Ubuntu or Debian:\nsudo apt install libx11-6 libx11-xcb1 libxcursor1 \
             libxi6 libxkbcommon0 libxkbcommon-x11-0",
            missing.join(", ")
        )
    })
}

fn exe() -> PathBuf {
    crate::update::exe_path().unwrap_or_else(|| "deepbind".into())
}

/// The command a user can run in a terminal instead of the button.
pub fn command() -> String {
    let exe = exe().display().to_string().replace('\'', "'\\''");
    format!("sudo '{exe}' {SETUP_ARG}")
}

/// Runs the setup through the desktop's password prompt, in the background.
pub fn run_as_admin() -> std::io::Result<std::process::Child> {
    Command::new("pkexec").arg(exe()).arg(SETUP_ARG).spawn()
}
