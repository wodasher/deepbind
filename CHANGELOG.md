# Changelog

## v1.5.1 — 2026-12-31

### Changed

- The Windows installer is now a Windows Installer package, `deepbind-setup.msi`, instead of `deepbind-setup.exe`. It installs to the same folder, still without administrator rights, and replaces an installation made with the old one. Profiles and settings are kept.

## v1.5.0 — 2026-12-24

### Added

- **Installer for Windows** (`deepbind-setup.exe`): installs for your user without administrator rights, with Start menu and desktop shortcuts and an entry in **Installed apps**. Existing profiles are kept, and automatic updates work as before. `deepbind.exe` is still available as a single file.

### Changed

- Automatic updates also check every 4 hours while Deepbind is open, not only on start.
- A downloaded update is compared with the SHA-256 published by GitHub before it is installed.

## v1.4.0 — 2026-12-23

### Added

- **Linux support** (x64), for Roblox running in Sober, on X11 and on Wayland through XWayland. It has the same macros, profiles, Test mode, tray icon and automatic updates as on Windows. Download `deepbind-linux-x86_64.tar.gz` and see [Linux](https://github.com/wodasher/deepbind#linux) in the README for the setup; on Wayland, Sober has to be switched to X11 once.

## v1.3.1 — 2026-12-21

### Added

- **Settings & about → Window → Detect Roblox automatically** (off by default): when a Roblox window appears and no game window is selected, Deepbind selects it and turns macros on. F8 and the switch still pause, an emergency stop (F12) is respected, and macros pause again when Roblox closes.

## v1.3.0 — 2026-12-20

### Added

- Automatic updates: on start, Deepbind checks the latest GitHub release, downloads and installs a newer `deepbind.exe`, and offers to restart. Turn it off or check by hand in **Settings & about → Updates**.

### Fixed

- Relentless Hunt uses the sequence tested in game: Flow State → 80 ms → Space → 50 ms → Basic Attack → 200 ms → Basic Attack → Basic Attack → Basic Attack. Unedited Relentless Hunt macros are updated on start.

## v1.2.6 — 2026-12-20

### Fixed

- Ankle Cutter now starts with Flow State and slides (Crouch while sprinting) before the ground slash, without the dodge.
- Relentless Hunt is no longer the same as Mayhem: Flow State, jump (Space), aerial attack, then Basic Attack again for the gap closer.
- Unedited Ankle Cutter and Relentless Hunt macros saved by earlier versions are updated on start.

## v1.2.5 — 2026-12-20

### Fixed

- Mayhem and Rising Star macros saved by earlier versions now get Flow State on start, as long as their steps were never edited.
- The Interface zoom slider applies the new zoom when you release the mouse button, instead of resizing the window under the pointer while dragging.

## v1.2.4 — 2026-12-20

### Changed

- The downloadable `deepbind.exe` has the Deepbind icon embedded again. Releases are now built with the toolchain that embeds it and fail if it is missing; `deepbind.ico` is attached to every release.
- The "+ New" template list is grouped into Movement & attacks, Mantras and Silentheart submenus.
- Mayhem and Rising Star now start with Flow State. Existing macros keep their steps; use "Reset to template" to get the new sequence.

## v1.2.3 — 2026-12-20

### Added

- New "Flow State" action in Game binds (unbound by default) that macro steps can use.
- New macro templates for Silentheart: Flow State, Ankle Cutter and Relentless Hunt. New Silentheart profiles include them; existing profiles can add them from the template list.

## v1.2.2 — 2026-12-19

### Changed

- Multiple macros in a profile can share the same shortcut. Turning one on switches the others off and keeps all their bindings.
- Select a different macro in the Mouse 4 or Mouse 5 menu to switch an active button to that macro.
- The Windows executable embeds the current salmon icon. Use the included `deepbind.ico` to refresh an existing shortcut in **Properties → Shortcut → Change Icon**.

## v1.2.1 — 2026-12-17

### Changed

- New geometric D app icon in the interface's salmon and dark graphite palette. The
  notification-area icon uses the new shape and continues to show the current state by colour.
- Updated the README screenshots for Macros, Game binds and Test mode.

## v1.2.0 — 2026-12-17

### Changed

- New "glass" look: translucent cards, buttons and bars over a soft, coloured backdrop, with rounder
  corners and light hairline borders. Colours follow a graphite and warm salmon palette.
- New app icon: a "DB" monogram on a peach-to-rose gradient with a glossy highlight (window, top bar
  and .exe). The notification-area icons still show the state colours.
- README now has screenshots.

## v1.1.0 — 2026-12-16

### Added

- Roll Parry template: Dodge, a short wait, then a tap of F (parry/block) during the dodge. It is
  listed under "From template" in the Macros tab and included, switched off, in new profiles. Change
  the key in the last step if your parry bind is not F; the 60 ms wait is a starting value.

## v1.0.0 — 2026-12-16

First public release.

### Added

- Manual PvP macros for Deepwoken: each physical press of a trigger (for example Mouse 4 or Mouse 5)
  runs at most one finite sequence of key and mouse events, only while the chosen Roblox window is in
  front.
- Macro editor with Tap, Press, Release, Click and Wait steps aimed at game actions, the macro's mantra
  slot or a specific key, with total duration, resolved keys and validation.
- Eight suggested macros (Roll Cancel, Uppercut, M1 Feint, Mantra Feint, M1 into Mantra,
  M1 Mantra Cancel, Mayhem, Rising Star) in the "PvP" and "Silentheart" profiles. All start switched
  off; their timings are starting values to adjust.
- Game binds per profile: changing a bind (for example Dodge Q → E) updates every macro that uses it.
- On-screen keyboard in your keyboard layout for choosing game binds, mantra slots and step keys:
  press the key or click it on screen. Esc cancels and Backspace clears.
- Rebind for triggers and global commands, including combinations such as Shift+Mouse 4, with
  conflict detection and trigger transfer.
- F8 pauses and resumes; F12 is an emergency stop that works everywhere and keeps macros off until
  you turn them on again. Both can be rebound.
- Test mode with simulated output: a five-button mouse drawing, an event log with timings and a
  timeline. Preview runs a macro once even if it is switched off.
- Settings → Input check: live counts of the keyboard and mouse-button events the hooks receive, and a
  "Reconnect input hooks" button.
- Tray icon that shows the state, with Show, Pause and Exit, and optional minimize to tray.
- Profile import and export (JSON), with full validation; imported macros arrive switched off.
- Automatic, atomic saving with a backup and recovery from a damaged config file.

### Safety

- Uses only public Windows APIs (low-level keyboard and mouse hooks and `SendInput`). No code
  injection, memory access, drivers, screen reading, auto-parry, loops or autoclicker.
- Always starts paused. A running sequence is cancelled when the game window loses focus, on pause,
  emergency stop or exit, releasing only the keys Deepbind holds.
- Keyboard auto-repeat, Deepbind's own events and keys sent by other software never start a macro.
- Rebind only listens while Deepbind's window is in front. If the keyboard hook misses a key there,
  the window still reads it, the hooks are reconnected and a warning is shown.

### Known limitations

- Not verified inside Roblox or Deepwoken, with every mouse model, or on multi-monitor and mixed-DPI
  setups. Timings are not guaranteed.
- If Roblox runs as administrator, Deepbind must too (Windows blocks input across privilege levels).
