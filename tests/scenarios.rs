//! End-to-end scenarios with the default profiles, the real engine and a
//! simulated clock / foreground window / output (no Windows input is sent).

use deepbind::engine::sim::{press, release, run_to_end, target, SimHost, GAME, OTHER, OWN};
use deepbind::engine::{Command, Engine, InputEvent, Mode, RunOutcome, Source, Status, Verdict};
use deepbind::input::{Hotkey, Input, Key, Mods};
use deepbind::profile::{self, default_profiles, GlobalHotkeys, Profile};
use deepbind::storage::{self, Config};
use std::time::Duration;

const CTRL: Input = Input::Key(Key::LCTRL);

fn pvp() -> Profile {
    default_profiles().remove(0)
}

fn enable(p: &mut Profile, names: &[&str]) {
    for m in &mut p.macros {
        if names.contains(&m.name.as_str()) {
            m.enabled = true;
        }
    }
}

fn engine_for(p: &Profile, mode: Mode) -> (Engine, SimHost) {
    let mut h = SimHost::new();
    let mut e = Engine::new();
    e.handle(
        Command::SetConfig(profile::engine_config(p, &GlobalHotkeys::default())),
        &mut h,
    );
    e.handle(Command::SetOwnWindow(OWN), &mut h);
    match mode {
        Mode::Test => h.fg = OWN,
        Mode::Live => {
            e.handle(Command::SetTarget(Some(target())), &mut h);
            h.fg = GAME;
        }
        Mode::Paused => {}
    }
    e.handle(Command::SetMode(mode), &mut h);
    (e, h)
}

fn texts(st: &Status) -> Vec<String> {
    st.test.runs[0]
        .events
        .iter()
        .map(|e| e.text.clone())
        .collect()
}

fn sent(h: &SimHost) -> Vec<String> {
    h.log_since(0).into_iter().map(|(_, s)| s).collect()
}

#[test]
fn test_mode_mouse4_shows_roll_cancel_with_q_and_right_button() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Test);
    assert_eq!(press(&mut e, &mut h, Input::MOUSE4), Verdict::Block);
    // Only the Mouse 4 button is lit while it is held.
    assert_eq!(
        e.status(&h).test.buttons,
        [false, false, false, true, false]
    );
    run_to_end(&mut e, &mut h);
    let st = e.status(&h);
    let run = &st.test.runs[0];
    assert_eq!(run.macro_name, "Roll Cancel");
    assert_eq!(run.trigger.as_deref(), Some("Mouse 4"));
    assert_eq!(run.outcome, RunOutcome::Finished);
    assert_eq!(texts(&st), ["Q down", "Q up", "Mouse 2 down", "Mouse 2 up"]);
    let times: Vec<f64> = run.events.iter().map(|e| e.at_ms).collect();
    assert_eq!(times, [0.0, 30.0, 90.0, 120.0], "relative times");
    assert!(h.sent.is_empty(), "Test mode never sends real input");
    release(&mut e, &mut h, Input::MOUSE4);
    assert_eq!(e.status(&h).test.buttons, [false; 5]);
}

#[test]
fn test_mode_mouse5_shows_ctrl_held_left_click_and_ctrl_released() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Test);
    press(&mut e, &mut h, Input::MOUSE5);
    assert_eq!(
        e.status(&h).test.buttons,
        [false, false, false, false, true]
    );
    run_to_end(&mut e, &mut h);
    let st = e.status(&h);
    assert_eq!(st.test.runs[0].macro_name, "Uppercut");
    assert_eq!(
        texts(&st),
        ["Ctrl down", "Mouse 1 down", "Mouse 1 up", "Ctrl up"]
    );
    assert!(h.sent.is_empty());
}

#[test]
fn changing_dodge_to_e_changes_what_mouse4_sends() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "Uppercut"]);
    p.binds.dodge = Some(Input::Key(Key::E));
    let (mut e, mut h) = engine_for(&p, Mode::Test);
    press(&mut e, &mut h, Input::MOUSE4);
    run_to_end(&mut e, &mut h);
    let st = e.status(&h);
    assert_eq!(
        st.test.runs[0].macro_name, "Roll Cancel",
        "trigger unchanged"
    );
    assert_eq!(texts(&st), ["E down", "E up", "Mouse 2 down", "Mouse 2 up"]);
}

#[test]
fn live_mode_sends_input_with_the_configured_timing() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    let t0 = h.ms();
    assert_eq!(press(&mut e, &mut h, Input::MOUSE4), Verdict::Block);
    run_to_end(&mut e, &mut h);
    let log: Vec<(u64, String)> = h.log_since(t0);
    assert_eq!(
        log,
        vec![
            (0, "Q down".to_string()),
            (30, "Q up".to_string()),
            (90, "Mouse 2 down".to_string()),
            (120, "Mouse 2 up".to_string()),
        ]
    );
    assert_eq!(release(&mut e, &mut h, Input::MOUSE4), Verdict::Block);
    // Uppercut on Mouse 5.
    h.sent.clear();
    press(&mut e, &mut h, Input::MOUSE5);
    run_to_end(&mut e, &mut h);
    assert_eq!(
        sent(&h),
        ["Ctrl down", "Mouse 1 down", "Mouse 1 up", "Ctrl up"]
    );
}

#[test]
fn shift_mouse4_runs_only_m1_feint() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "M1 Feint"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    press(&mut e, &mut h, Input::Key(Key::LSHIFT));
    assert_eq!(press(&mut e, &mut h, Input::MOUSE4), Verdict::Block);
    run_to_end(&mut e, &mut h);
    assert_eq!(
        sent(&h),
        ["Mouse 1 down", "Mouse 1 up", "Mouse 2 down", "Mouse 2 up"]
    );
}

#[test]
fn outside_roblox_and_while_paused_mouse4_keeps_working_normally() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    h.fg = OTHER; // e.g. a browser: Back must keep working
    assert_eq!(press(&mut e, &mut h, Input::MOUSE4), Verdict::Pass);
    assert_eq!(release(&mut e, &mut h, Input::MOUSE4), Verdict::Pass);
    h.fg = GAME;
    e.handle(Command::SetMode(Mode::Paused), &mut h);
    assert_eq!(press(&mut e, &mut h, Input::MOUSE4), Verdict::Pass);
    run_to_end(&mut e, &mut h);
    assert!(h.sent.is_empty());
}

#[test]
fn keyboard_repeat_and_own_output_never_retrigger() {
    let mut p = pvp();
    let rc = p.macros[0].id;
    p.macro_by_id_mut(rc).unwrap().trigger = Hotkey::parse("Q"); // same key it sends
    enable(&mut p, &["Roll Cancel"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    let q = Input::Key(Key::Q);
    press(&mut e, &mut h, q);
    for _ in 0..10 {
        press(&mut e, &mut h, q); // auto-repeat
        let echo = InputEvent {
            input: q,
            down: true,
            source: Source::Deepbind,
        };
        assert_eq!(e.on_input(echo, &mut h), Verdict::Pass);
        h.now += Duration::from_millis(5);
    }
    run_to_end(&mut e, &mut h);
    assert_eq!(h.sent.len(), 4, "exactly one sequence: {:?}", sent(&h));
}

#[test]
fn alt_tab_mid_uppercut_releases_ctrl_and_never_resumes() {
    let mut p = pvp();
    enable(&mut p, &["Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    press(&mut e, &mut h, Input::MOUSE5);
    h.now += Duration::from_millis(10);
    h.fg = OTHER;
    e.on_foreground_changed(&mut h);
    e.poll(&mut h);
    assert_eq!(sent(&h), ["Ctrl down", "Ctrl up"]);
    h.fg = GAME;
    e.on_foreground_changed(&mut h);
    h.now += Duration::from_secs(1);
    run_to_end(&mut e, &mut h);
    assert_eq!(sent(&h), ["Ctrl down", "Ctrl up"]);
}

#[test]
fn f12_while_uppercut_holds_ctrl() {
    let mut p = pvp();
    enable(&mut p, &["Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    press(&mut e, &mut h, Input::MOUSE5);
    h.now += Duration::from_millis(10);
    press(&mut e, &mut h, Input::Key(Key::F12));
    assert_eq!(sent(&h), ["Ctrl down", "Ctrl up"]);
    assert_eq!(e.mode(), Mode::Paused);
    assert!(e.emergency_latched());
    release(&mut e, &mut h, Input::Key(Key::F12));
    press(&mut e, &mut h, Input::Key(Key::F8));
    assert_eq!(e.mode(), Mode::Paused, "F8 cannot undo an emergency stop");
}

#[test]
fn user_already_holding_ctrl_keeps_it() {
    let mut p = pvp();
    let up = p.macros[1].id;
    p.macro_by_id_mut(up).unwrap().trigger = Some(Hotkey::new(Mods::CTRL, Input::MOUSE5));
    enable(&mut p, &["Uppercut"]);
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    press(&mut e, &mut h, CTRL);
    assert_eq!(press(&mut e, &mut h, Input::MOUSE5), Verdict::Block);
    run_to_end(&mut e, &mut h);
    assert_eq!(
        sent(&h),
        ["Mouse 1 down", "Mouse 1 up"],
        "Ctrl neither pressed nor released"
    );
}

#[test]
fn preview_runs_a_disabled_macro_without_enabling_it() {
    let p = pvp();
    let (mut e, mut h) = engine_for(&p, Mode::Test);
    let m = &p.macros[2]; // M1 Feint, switched off
    assert!(!m.enabled);
    e.handle(
        Command::Preview(profile::preview(m, &p.binds).unwrap()),
        &mut h,
    );
    run_to_end(&mut e, &mut h);
    let st = e.status(&h);
    assert!(st.test.runs[0].preview);
    assert_eq!(st.test.runs[0].outcome, RunOutcome::Finished);
    assert_eq!(
        texts(&st),
        ["Mouse 1 down", "Mouse 1 up", "Mouse 2 down", "Mouse 2 up"]
    );
    assert!(profile::engine_config(&p, &GlobalHotkeys::default())
        .macros
        .is_empty());
}

#[test]
fn mantra_macros_need_a_slot_before_they_can_run() {
    let mut p = pvp();
    let g = GlobalHotkeys::default();
    let idx = p
        .macros
        .iter()
        .position(|m| m.name == "Mantra Feint")
        .unwrap();
    p.macros[idx].trigger = Hotkey::parse("F5");
    let c = profile::check_macro(&p, &p.macros[idx], &g);
    assert_eq!(c.first_error().as_deref(), Some("Choose a mantra slot"));
    p.macros[idx].mantra_slot = Some(3);
    p.macros[idx].enabled = true;
    let (mut e, mut h) = engine_for(&p, Mode::Live);
    press(&mut e, &mut h, Input::Key(Key::from_vk(0x74).unwrap()));
    run_to_end(&mut e, &mut h);
    assert_eq!(sent(&h), ["3 down", "3 up", "Mouse 2 down", "Mouse 2 up"]);
}

#[test]
fn switching_macros_on_a_shared_trigger_keeps_both_bindings() {
    let mut p = pvp();
    let g = GlobalHotkeys::default();
    let (rc, up) = (p.macros[0].id, p.macros[1].id);
    let mouse4 = Some(Hotkey::plain(Input::MOUSE4));
    p.set_macro_binding(rc, mouse4, true, &g).unwrap();
    p.set_macro_binding(up, mouse4, false, &g).unwrap();
    assert!(p.macro_by_id(rc).unwrap().enabled);

    let (mut e, mut h) = engine_for(&p, Mode::Test);
    press(&mut e, &mut h, Input::MOUSE4);
    run_to_end(&mut e, &mut h);
    release(&mut e, &mut h, Input::MOUSE4);
    assert_eq!(e.status(&h).test.runs[0].macro_name, "Roll Cancel");

    assert_eq!(
        p.set_macro_binding(up, mouse4, true, &g)
            .unwrap()
            .as_deref(),
        Some("Roll Cancel")
    );
    assert!(!p.macro_by_id(rc).unwrap().enabled);
    e.handle(Command::SetConfig(profile::engine_config(&p, &g)), &mut h);
    press(&mut e, &mut h, Input::MOUSE4);
    run_to_end(&mut e, &mut h);
    release(&mut e, &mut h, Input::MOUSE4);
    assert_eq!(e.status(&h).test.runs[0].macro_name, "Uppercut");

    let err = p
        .set_macro_binding(rc, Hotkey::parse("F12"), true, &g)
        .unwrap_err();
    assert!(err.contains("Emergency stop"), "{err}");
    assert!(p.macro_by_id(up).unwrap().enabled);
    p.set_macro_binding(rc, p.macro_by_id(rc).unwrap().trigger, true, &g)
        .unwrap();
    assert_eq!(p.macro_by_id(rc).unwrap().trigger, mouse4);
    assert_eq!(p.macro_by_id(up).unwrap().trigger, mouse4);
    assert!(!p.macro_by_id(up).unwrap().enabled);
    assert_eq!(profile::engine_config(&p, &g).macros[0].id, rc);
}

#[test]
fn persistence_round_trip_keeps_binds_switches_and_timings() {
    let dir = std::env::temp_dir().join(format!("deepbind-scenario-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut cfg = Config::default();
    {
        let p = cfg.active_mut();
        p.binds.dodge = Some(Input::Key(Key::E));
        p.macros[0].enabled = true;
        p.macros[0].steps[1].ms = 75;
        p.macros[1].trigger = p.macros[0].trigger;
    }
    cfg.settings.first_run_done = true;
    storage::save(&dir, &cfg).unwrap();
    let loaded = storage::load(&dir);
    assert!(loaded.notices.is_empty(), "{:?}", loaded.notices);
    assert_eq!(loaded.config, cfg);
    let (mut e, mut h) = engine_for(loaded.config.active(), Mode::Live);
    press(&mut e, &mut h, Input::MOUSE4);
    run_to_end(&mut e, &mut h);
    let log = h.log_since(1000);
    assert_eq!(log[0], (0, "E down".to_string()));
    assert_eq!(
        log[2],
        (105, "Mouse 2 down".to_string()),
        "30 ms hold + 75 ms wait"
    );
    // Damage the file: the backup is used and the damaged file is kept.
    storage::save(&dir, &cfg).unwrap();
    std::fs::write(storage::config_path(&dir), "{\"profiles\": [oops").unwrap();
    let recovered = storage::load(&dir);
    assert_eq!(recovered.config, cfg);
    assert!(!recovered.notices.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn imported_profiles_are_validated_and_switched_off() {
    let mut p = pvp();
    enable(&mut p, &["Roll Cancel", "Uppercut"]);
    let g = GlobalHotkeys::default();
    let (q, _) = profile::import_profile(&profile::export_profile(&p), &g, &["PvP"]).unwrap();
    assert!(q.macros.iter().all(|m| !m.enabled));
    assert_eq!(q.name, "PvP (2)");
    let bad = profile::export_profile(&p).replace("\"ms\": 60", "\"ms\": 0");
    assert!(
        profile::import_profile(&bad, &g, &[]).is_err(),
        "a 0 ms wait is rejected"
    );
}
