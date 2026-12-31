# Handoff — Deepbind

## Objective and current state

Deepbind is a Windows 11 and Linux x64 desktop app (Rust, egui/eframe) that runs configurable manual PvP macros
for Deepwoken (Roblox). It only acts while the selected Roblox window is in front, and only through
`SendInput` and low-level hooks (Windows) or evdev and uinput (Linux).

**Current release: v1.4.0** (Linux support; tag `v1.4.0`, commit `fa806db`).
**Next release: v1.5.0** (Windows installer, updater improvements), prepared; the user still has to
push the tag `v1.5.0`. The user confirmed that
automatic updates (1.3.0 → 1.3.1) and automatic Roblox detection work.

## Done (v1.2.3 → v1.3.1)

- **Flow State:** a bindable action in Game binds, unbound by default. The user binds it to Z.
- **Silentheart templates:** Flow State, Mayhem, Rising Star, Ankle Cutter and Relentless Hunt all
  start with Flow State.
  - **Relentless Hunt:** the user's tested sequence: Flow State → 80 → Space → 50 → M1 → 200 → M1, M1, M1.
  - **Ankle Cutter:** built from the wiki ("ground slash while sliding"): Flow State → Crouch held → 100 → M1 → 40 → release.
- **Template upgrades:** `profile::upgrade_templates`, run in `storage::Config::sanitize` on load,
  replaces a template macro's steps when they exactly match a known older version, so user-edited
  macros are never touched. Old sequences are listed in `previous_template_steps`.
- **"+ New" menu:** templates are grouped into submenus (Movement & attacks / Mantras / Silentheart)
  through `Template::group()` and `Template::GROUPS`.
- **Interface zoom slider:** applies only when the mouse button is released (`App::zoom_drag`).
- **Icon:** always embedded in the exe (GNU toolchain only, see constraints). `deepbind.ico` is
  attached to every release.
- **Auto-update:** `src/update.rs` plus `src/win32/http.rs` (WinHTTP), with the setting
  `auto_update` (default on). It renames the running exe to `.old`, writes the new one in its place,
  and restarts with `--after-update` (the new instance waits up to 10 s for the single-instance mutex).
  The `.old` file is deleted on the next start.
- **Detect Roblox automatically:** setting `auto_roblox` (default off). Once a second while no target
  is selected, if exactly one Roblox window exists, it selects it and sets `Mode::Live`. It does not
  turn macros on after an emergency stop or while the Test tab is open, and a manual pause is
  respected while the window stays selected.
- **CI:** `build.yml` builds, tests and checks the icon on every push. `release.yml` publishes a
  release on `v*` tags, and can be re-run for an existing tag with workflow_dispatch (input `tag`).

## Linux support (v1.4.0)

- `src/linux/` mirrors the functions of `src/win32/`; the UI uses either through `crate::platform`.
  `src/win32/` was not changed.
- **Input:** `devices.rs` reads `/dev/input/event*` and sends through two uinput devices. A device is
  grabbed only while `Engine::swallows` says one of its inputs may have to be blocked, and only while
  nothing is held on it, so keys cannot get stuck and a hang outside the game cannot lock the input.
- **Threads:** the engine thread never talks to the X server; `x11::Watcher` publishes the active
  window, open windows and layout changes.
- **Windows and focus:** X11/XWayland only. Wayland has no API for this, so Sober must run with
  `--nosocket=wayland` (README).
- **Keys:** `keymap.rs` gives the layout-based virtual keys of Windows. Xorg gives new keyboards the
  default layout and overwrites `_XKB_RULES_NAMES`, so the layout is read before the virtual keyboard is
  created and then set on it.
- **Permissions:** `deepbind --setup-input` installs the udev rule (`packaging/linux/`).
- **Tested** in a QEMU VM with emulated USB devices, xev as the game. **Not tested:** Sober, a real
  Wayland desktop, physical devices, the pkexec prompt. Sober's window class is assumed to be
  `org.vinegarhq.Sober` or `sober`.

## Installer and updater

- `packaging/windows/installer.wxs` (WiX 5) builds `deepbind-setup.msi`: per user, in
  `%LOCALAPPDATA%\Programs\Deepbind`, because the updater must be able to replace `deepbind.exe`.
  It refuses to run while Deepbind is open (any process named `deepbind.exe`).
  It replaced the NSIS `deepbind-setup.exe` of v1.5.0, which Defender flagged, and removes what that
  one left. The files are still unsigned.
  `package.ps1` builds it, `test-installer.ps1` tests it on the Windows CI runner.
- The updater looks for the exact asset names `deepbind.exe` and `deepbind-linux-x86_64`; never rename
  them. It updates installed and single-file copies the same way.

## Pending / unverified

- The Ankle Cutter, Mayhem and Rising Star timings are untested starting values. Ask the user for
  in-game-tested sequences and update `Template::steps`, adding the replaced sequence to
  `previous_template_steps`.
- Existing user profiles are not given new templates automatically. Only new profiles are; users
  add the rest from "+ New".
- The `release-v1.2.3/` folder in the working tree is a local leftover. It is git-excluded and not
  in the repo.

## Architectural decisions

- **Actions:** macros refer to game actions (`Action`, resolved through the profile's `GameBinds`)
  or to literal keys (`Target::Key`). Rising Star uses a literal Ctrl, Relentless Hunt a literal
  Space, and Roll Parry a literal F.
- **Startup:** the master switch is never stored, so the app always starts paused, except through
  the opt-in `auto_roblox`.
- **Config:** saved in `%LOCALAPPDATA%\Deepbind\config.json` with an atomic write and a `.bak`.
  `Settings` uses `#[serde(default)]`, so new fields need no format bump (`CONFIG_VERSION` = 1).
- **Releases:** the version comes from `Cargo.toml`, and the release notes are the matching
  `## vX.Y.Z — date` section of `CHANGELOG.md` (extracted with awk in `release.yml`).

## Files

| File | Purpose |
|---|---|
| `src/profile.rs` | Actions, GameBinds, Templates (names, groups, notes, steps), template upgrades, validation (`check_sequence`), default profiles, most unit tests |
| `src/storage.rs` | Settings, Config, load/save, sanitize (runs the template upgrades) |
| `src/update.rs` | Version comparison, GitHub latest-release parsing, install/rename logic |
| `src/win32/http.rs` | WinHTTP HTTPS GET |
| `src/win32/instance.rs` | Single instance mutex, `--after-update` wait |
| `src/win32/window_list.rs` | Window enumeration, `looks_like_roblox` |
| `src/ui/mod.rs` | App state, dialogs, update flow, Roblox auto-detect, window picker, master switch |
| `src/ui/settings.rs` | Settings tab (zoom, auto-detect, Updates section) |
| `src/ui/macros.rs` | Macro list, "+ New" grouped menu, step editor |
| `src/ui/binds.rs` | Game binds tab |
| `build.rs` | Generates the icon/manifest/version resource; embeds it with `windres` (GNU only). `DEEPBIND_REQUIRE_RESOURCES=1` makes a missing icon fail the build |
| `.github/workflows/build.yml`, `release.yml` | CI build/test/icon check; tag-triggered release with `deepbind-setup.msi`, `deepbind.exe`, `deepbind.ico` and the Linux files, published together |
| `README.md`, `CHANGELOG.md` | User docs (macro table, Updates, Detect Roblox); release notes source |
| `tests/scenarios.rs`, `tests/win32_smoke.rs` | Integration tests (run on the Windows CI runner) |

## Known bugs and resolved pitfalls

- **Release exe without an icon** (v1.2.3): the release was built with MSVC, but `build.rs` only
  embeds resources with GNU. Fixed: the workflows use `x86_64-pc-windows-gnu`, require resources,
  and check the `.rsrc` section.
- **Release workflow didn't find the icon** (v1.2.4): newer Cargo writes
  `target/<triple>/release/build/deepbind/<hash>/out`. Fixed with the glob `build/deepbind*/out`.
- **Duplicate templates:** Mayhem and Relentless Hunt once had identical steps. The test
  `template_sequences_are_distinct` now guards against it.
- No open bugs are known.

## Next steps

1. Get in-game-tested sequences for Ankle Cutter, Mayhem and Rising Star from the user and update
   their templates (with upgrade entries).
2. For each change: add an `## Unreleased` section to `CHANGELOG.md`, push, wait for the `Build`
   workflow, then push to `main`.
3. To release: bump `Cargo.toml` (and `Cargo.lock` with `cargo update -p deepbind --offline`) and
   rename `Unreleased` to `## vX.Y.Z — YYYY-MM-DD`. Push to `main`, and have the user push the tag.

## Constraints and requirements

- **Cloud session limits:** the session's GitHub proxy blocks creating releases, pushing tags and
  writing refs through the API. Only the user can push tags, from `C:\Users\sergi\deepbind` in
  PowerShell (`git fetch origin main`, `git tag vX.Y.Z origin/main`, `git push origin vX.Y.Z`).
  Pushing commits to the branch and to `main` works.
- **Branch:** develop on `claude/brave-rubin-od2gjg`, then fast-forward `main` after CI passes.
- **Local checks:** `cargo test` runs on Linux. Cross-check Windows with
  `cargo build/test --no-run --target x86_64-pc-windows-gnu` (needs `gcc-mingw-w64-x86-64`).
  The Windows tests only really run on the Windows CI runner (Wine crashes).
- **Templates:** game input sequences must not be guessed. Ask the user (wiki text or tested
  sequences). Timings are starting values for the user to adjust in Test mode.
- **Language:** the user writes in Portuguese (pt-PT). The UI, docs and commits are in English.
