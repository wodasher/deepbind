# Deepbind

<img src="docs/deepbind-icon.png" alt="Deepbind app icon" width="96" height="96">

Deepbind is a desktop app for Windows 11 and Linux (x64) for configuring and running **manual PvP macros** for
Deepwoken (Roblox). Each physical press of a trigger, for example Mouse 4 or Mouse 5, runs **at most one
finite sequence** of key and mouse events, and only while the Roblox window you picked is in front.

> **Risk of sanctions.** Macros can lead to bans in Roblox experiences, including Deepwoken. Check the
> current rules of the experience and of Roblox before using them. You are responsible for how you use
> this tool.

## Screenshots

In v1.2.2, Roll Cancel and Uppercut can share Mouse 4. In the example below, only Roll Cancel is enabled.

![Macros tab: Roll Cancel and Uppercut share Mouse 4, with only Roll Cancel switched on](docs/screenshots/macros.png)

![Game binds tab: actions and mantra slots](docs/screenshots/game-binds.png)

![Test mode: simulated output with the mouse drawing](docs/screenshots/test-mode.png)

## What it does and does not do

- It uses only public system interfaces. On Windows: low-level keyboard and mouse hooks
  (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) and `SendInput`. On Linux: `evdev` to read the keyboard and mouse,
  `uinput` to send keys and clicks, and X11 to see which window is in front.
- It does **not** inject code into Roblox, read or write game memory, install drivers, touch network
  traffic, read the screen, detect opponents, parry automatically or run autonomous loops. It never
  stores what you type.
- There is no autoclicker. For continuous attacks, use the game's "Hold to Attack" setting, if it is
  available.
- Only presses on the device itself start a sequence. Keyboard auto-repeat, Deepbind's own events and
  keys sent by other software never do. New triggers are ignored while a sequence is running.
- Keys that mouse or keyboard software sends on your behalf (for example a Razer Synapse remap) still
  work for Rebind, for F8/F12 and as modifiers, but they do not start macros. Deepbind shows a short
  message when that happens.
- A sequence is cancelled, and never resumed, when the game window loses focus (Alt+Tab), when you
  pause, press the emergency stop, switch off the macro, change profile or exit, or when an error
  occurs. Only keys that Deepbind itself is holding are released. Keys you are physically holding are
  left alone.
- Outside the selected game window, while paused, or for a macro that is switched off, every key and
  button behaves normally. Mouse 4 and Mouse 5 still work as Back and Forward in a browser.

## Download

**Windows:** get `deepbind-setup.msi` from the [Releases](../../releases) page and run it. It installs
Deepbind for your user in `%LOCALAPPDATA%\Programs\Deepbind`, without administrator rights, and adds
shortcuts. Remove it in **Settings → Apps → Installed apps**; profiles and settings are kept. If you used
`deepbind-setup.exe` from v1.5.0, the new installer replaces that installation.

If you prefer no installation, get `deepbind.exe` instead: a single file you can put anywhere. Both use
the same profiles and update themselves. Windows SmartScreen may warn about an unrecognised app because
the files are not code-signed. See [CHANGELOG.md](CHANGELOG.md) for what changed
in each version.

**Linux:** see [Linux](#linux) below.

Windows shortcuts use the icon embedded in the current `deepbind.exe`. To refresh an existing
shortcut, open **Properties → Shortcut → Change Icon** and select the updated executable.

## Linux

Deepbind works with Roblox running in [Sober](https://sober.vinegarhq.org), on X11 and on Wayland with
XWayland (standard on GNOME, KDE Plasma, Sway and Hyprland).

1. Download `deepbind-linux-x86_64.tar.gz` from the [Releases](../../releases) page and install it:

   ```bash
   tar xzf deepbind-linux-x86_64.tar.gz && ./deepbind-linux-x86_64/install.sh
   ```

   This copies Deepbind to `~/.local/bin`, adds it to the applications menu and asks for your password
   once to allow input access. `install.sh --uninstall` removes it.
2. **On Wayland**, make Sober use X11, because Wayland does not tell other programs which window is in
   front. Close Sober, run this once and start it again:

   ```bash
   flatpak override --user --nosocket=wayland --socket=x11 org.vinegarhq.Sober
   ```

   To undo it, use the same command with `--socket=wayland`.

If your game window is not recognised, switch on **Settings & about → Window → List all windows** and
choose it by hand.

**Input access.** Linux only lets administrators read keyboards and send input. `deepbind --setup-input`
(run by the installer, or with the **Allow input access** button) installs the udev rule
`/etc/udev/rules.d/70-deepbind.rules`, which allows it for the user logged in at the computer. Every
program that user runs then has the same access, so any of them could read what you type. It needs a
distribution with systemd-logind or elogind; elsewhere, add your user to the group that owns
`/dev/input/event*` and give it access to `/dev/uinput`.

**What is different from Windows**

- To hide a trigger from the game, Deepbind takes over that mouse or keyboard while the game is in front
  and passes everything else on through a virtual device. The change happens only while nothing is held
  on the device, so the first press after switching to the game can still reach it. If pointer speed is
  set per device on your desktop, give "Deepbind virtual mouse" the same setting, or switch on "Also send
  the trigger to the game", which avoids the take-over.
- Remappers such as keyd or input-remapper count as other software: keys they send do not start macros.
- Triggers on touchpads and other devices with absolute positions work but cannot be hidden from the game.
- GNOME needs the AppIndicator extension for the tray icon. Without a notification area, minimizing works
  as for any other window.

## Build (Linux)

With Rust (stable) and a C compiler, `./build.sh` runs the lints and tests and creates the executable and
the archive in `dist/`. `./build.sh --release-only` skips the checks. The interface loads libX11,
libX11-xcb, libXcursor, libXi, libxkbcommon and libxkbcommon-x11 when it starts.

## Build (Windows, PowerShell)

Requirements:

- Rust (stable) from <https://rustup.rs>.
- For the GNU toolchain (`stable-x86_64-pc-windows-gnu`), as used here: MinGW-w64 binutils on
  `PATH`, for example WinLibs: `winget install BrechtSanders.WinLibs.POSIX.MSVCRT`. The `windows`
  crate needs `dlltool` and `as`, and `windres` embeds the icon, manifest and version information.
- The MSVC toolchain also builds the app. The icon and manifest are then not embedded and the build
  prints a warning.

From the project folder:

```powershell
# Formatting check, clippy (warnings are errors), tests and the release build:
powershell -ExecutionPolicy Bypass -File .\build.ps1

# Release build only:
powershell -ExecutionPolicy Bypass -File .\build.ps1 -ReleaseOnly
```

`build.ps1` adds `%USERPROFILE%\.cargo\bin` and a WinLibs installation from winget to `PATH` for the
current session. To run the steps yourself:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;<WinLibs folder>\mingw64\bin;$env:PATH"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

**The executable is `target\release\deepbind.exe`.** It is a single file that needs no extra DLLs
(it imports only Windows system DLLs), so you can copy it anywhere. Start it with a double-click or:

```powershell
.\target\release\deepbind.exe
```

Deepbind runs as a normal user (asInvoker). If Roblox runs as administrator, Windows blocks input from
non-elevated applications (UIPI). Run both at the same level.

## Using it

1. Deepbind **always starts paused**. The first start explains the basics and the risks.
2. Choose the Roblox window in **Game window** at the top ("Use Roblox window" appears when one is
   found), then turn on **Enable macros**. The status shows *Waiting for Roblox* until that window is
   in front, then *Active*.
3. Mouse 4 and Mouse 5 are shown at the top. Pick a macro for each and switch it on there, or use the
   **Macros** tab.
4. **F8** pauses and resumes. Pause before typing in the Roblox chat. **F12** is the emergency stop. It
   works everywhere, cancels the running sequence, releases held keys and keeps macros off until you
   turn on *Enable macros* again (F8 cannot undo it). Both can be changed in **Settings**, but they
   cannot be cleared, use Mouse 1 or Mouse 2, or overlap a macro trigger.
5. The tray icon shows the state by colour and has *Show Deepbind*, *Pause macros* and *Exit*. With
   "Minimize to the notification area" on, minimizing hides the taskbar button.

### Tabs

- **Macros**: list with search, switches and triggers, plus an editor. Each step is *Tap*, *Press*,
  *Release*, *Click* or *Wait*, aimed at an action (Dodge, Basic Attack, Feint/Cancel, Crouch), the
  macro's mantra slot or a specific key. You can insert, reorder and remove steps. The editor shows the
  total duration, the resolved keys and the checks. **Rebind** waits until the button that opened it is
  released, captures combinations such as Shift+Mouse 4, and treats Esc as cancel and Backspace as
  clear. Macros are suspended while it waits. Macros can share a trigger. Switching one on switches
  off the other macros with that trigger and keeps their bindings. If Mouse 4 or Mouse 5 is already
  on, selecting another valid macro in the top bar switches to it. Shift+Mouse 4 never also runs the
  Mouse 4 macro. "Also send the trigger to the game" (pass-through) is set per macro.
- **Game binds**: the keys the game receives, per profile. Changing one (for example Dodge Q → E)
  updates every macro that uses it, while triggers stay the same. Clicking a bind or mantra slot (or a
  step's specific key) opens an **on-screen keyboard** in your keyboard layout. Press the key, press
  Mouse 3/4/5, or click the key or mouse button on screen. Keys used by another bind have an amber
  outline. Esc cancels and Backspace clears, and Cancel / Clear bind do the same.
- Rebind only listens while Deepbind's own window is in front, so it never takes a click or key meant
  for another application. If Deepbind's window receives a key that the keyboard hook missed, the key
  is still used, the hook is reconnected and a warning is shown.
- **Test mode**: the same engine with **simulated output**, so nothing is sent to any application. It
  shows a five-button mouse drawing, every simulated event with its time from the start of the run, and
  a timeline. Preview runs a macro once even if it is switched off. Leaving the tab returns to *Paused*.
- **Settings & about**: global commands, tray behaviour, interface zoom, the window list option ("List
  all windows", for testing with e.g. Notepad), the data folder and the limitations. **Input check**
  shows live counts of the key and mouse-button events Deepbind's hooks receive (from the keyboard and
  from other programs) and has a "Reconnect input hooks" button. Only counts are kept, never which
  keys. If the keyboard count does not go up when you type, F8/F12 and keyboard triggers will not work.

### Suggested macros (all start switched off)

Timings are **starting values, not perfect values**. They depend on weapon, animation, ping and game
version. Adjust them and check the result in Test mode. Tap and Click hold the key for 30 ms.

| Macro | Suggested trigger | Default sequence |
|---|---|---|
| Roll Cancel | Mouse 4 | Tap Dodge → 60 ms → Click Feint/Cancel |
| Uppercut | Mouse 5 | Press Crouch → 40 ms → Click Basic Attack → 40 ms → Release Crouch |
| M1 Feint | Shift + Mouse 4 | Click Basic Attack → 120 ms → Click Feint/Cancel |
| Mantra Feint | — | Tap mantra slot → 150 ms → Click Feint/Cancel |
| M1 into Mantra | — | Click Basic Attack → 120 ms → Tap mantra slot |
| M1 Mantra Cancel | — | Click Basic Attack → 120 ms → Tap mantra slot → 150 ms → Click Feint/Cancel |
| Mayhem | — | Tap Flow State → 80 ms → Tap Dodge → 40 ms → Click Basic Attack |
| Rising Star | — | Tap Flow State → 80 ms → Press Ctrl → 40 ms → Click Feint/Cancel → 40 ms → Release Ctrl |
| Roll Parry | — | Tap Dodge → 60 ms → Tap F (parry/block) |
| Flow State | — | Tap Flow State |
| Ankle Cutter | — | Tap Flow State → 80 ms → Press Crouch → 100 ms → Click Basic Attack → 40 ms → Release Crouch (while sprinting) |
| Relentless Hunt | — | Tap Flow State → 80 ms → Tap Space → 50 ms → Click Basic Attack → 200 ms → Click Basic Attack → Tap Basic Attack → Tap Basic Attack |

The "PvP" profile contains the first six. "Silentheart" contains Roll Cancel, Uppercut, M1 Feint, Mayhem,
Rising Star, Flow State, Ankle Cutter and Relentless Hunt. Flow State is a Game binds action that starts
unbound: set its key before switching on a macro that uses it. Macros that use a mantra need a slot chosen in the editor before they can be switched
on. Rising Star depends on the abilities you have unlocked and on your character's state.

## Detect Roblox automatically

Off by default. With **Settings & about → Window → Detect Roblox automatically** on, you do not need
to pick the game window: when a Roblox window appears and none is selected, Deepbind selects it and
turns macros on. Pausing with F8 or the switch is not undone while Roblox stays open, an emergency
stop (F12) keeps macros off, and when Roblox closes the selection is cleared and macros pause until
it is detected again.

## Updates

With **Settings & about → Updates → Update automatically** on (the default), Deepbind checks the latest
release on GitHub when it starts and every 4 hours while it is open. If it is newer, the executable for
your system is downloaded, compared with the SHA-256 that GitHub publishes for it, and put in place of
the running one (on Windows the old file is kept as `deepbind.exe.old` until the next start), and
Deepbind offers to restart. **Check now** checks at any time. Profiles and settings are kept. The
installer uses a folder where this works; if you use the single file, keep `deepbind.exe` in a folder you
can write to (not `Program Files`), or the update cannot be installed.

## Data

- Settings and profiles: `%LOCALAPPDATA%\Deepbind\config.json` on Windows,
  `~/.config/deepbind/config.json` on Linux, saved automatically. Each save writes a
  temporary file, flushes it, keeps the previous version as `config.json.bak` and then replaces the
  file.
- A damaged file is kept as `config.corrupt-<time>.json`. Deepbind then loads the backup, or the
  defaults if there is no backup, and tells you.
- Profiles can be exported and imported as JSON. Imported profiles are fully validated and arrive with
  every macro switched off.
- "Enable macros" is never stored, so Deepbind always starts paused.
- Internal errors are written to `crash.log` in the same folder.
- Optional: set the environment variable `DEEPBIND_DATA_DIR` to use another folder, for example for a
  portable copy.

## Verification status

**Automated tests: over 100 tests (`cargo test`), all with simulated input, output, clock and foreground
window.** The engine is a pure state machine, so these tests run its real logic. Coverage:

- Mouse 4 / Mouse 5, including the exact simulated output and timing of Roll Cancel and Uppercut, and
  Dodge rebound to E.
- Modifiers and exact combo matching (Shift+Mouse 4 does not run the Mouse 4 macro).
- Shared triggers and exclusive activation, global hotkey rules, keyboard auto-repeat, and recursion through
  Deepbind's own events.
- Alt+Tab mid-sequence (Ctrl released, never resumed), F12 while Uppercut holds Ctrl, and the user
  already holding Ctrl.
- Pass-through outside the game, while paused and for disabled macros.
- Rebind capture (including keys sent by keyboard software, only while Deepbind is in front, stale
  held keys), the on-screen keyboard layout and key mapping, Preview of disabled macros, validation,
  import/export, persistence round trip and corruption recovery.

**Windows, checked on the development machine:**

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and
  `cargo build --release` pass.
- The release exe imports only Windows system DLLs and carries its icon, manifest and version
  information.
- The app was started, and each tab plus the first-start dialog was opened through UI Automation and
  inspected in window captures.
- In a test copy, a mantra slot was bound by clicking Z on the on-screen keyboard, and by a key sent
  straight to Deepbind's window (the path used when the hook misses a key). Cancel kept the old bind.

**Windows, not verified:**

- Behaviour with a physical mouse, its side buttons and real key presses (the global hook path was not
  exercised with real input).
- Anything inside Roblox or Deepwoken, including whether the game accepts the generated input and
  whether the timings achieve the intended technique.
- Real-world timing accuracy under load.
- The tray menu and minimize-to-tray behaviour, and multi-monitor or mixed-DPI setups.

**Linux**, checked in a virtual machine (Ubuntu kernel, Xorg with openbox, emulated USB keyboard and mouse,
a stand-in window as the game):

- Hidden mouse and keyboard triggers, sequences and their order, F8, F12 in the middle of a sequence,
  switching windows, Rebind, Test mode, French layout, layout change, unplugging a mouse with a button held, and
  killing Deepbind in the middle of a sequence without a key staying down.
- Permission setup, tray menu, minimize to tray, second start and closing.

**Linux, not verified:** Sober and Roblox themselves, a real Wayland desktop, physical devices, and the
password prompt of the **Allow input access** button.

Ignored tests in `tests/linux_smoke.rs` and three in `tests/win32_smoke.rs` need a real desktop. The Windows
ones exercise the real Win32 pieces (hooks, `SendInput` with F24, window list). Run them
manually with:

```powershell
cargo test --test win32_smoke -- --ignored --test-threads=1
```

Deepbind is not affiliated with Roblox or Deepwoken.
