//! Profiles, game binds, macros, the nine PvP templates, validation and
//! resolution of macros into engine operations.
//!
//! A macro's *trigger* is the physical shortcut that starts it. Its steps
//! refer to *game binds* (Dodge, Basic Attack, …) by name, so changing a
//! game bind changes what every macro sends while triggers stay the same.

use crate::engine::{ArmedMacro, EngineConfig, Op};
use crate::input::{Hotkey, Input, Key};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

pub const MANTRA_SLOTS: usize = 10;
pub const WAIT_MIN_MS: u32 = 1;
pub const WAIT_MAX_MS: u32 = 2000;
pub const HOLD_MAX_MS: u32 = 1000;
pub const TOTAL_MAX_MS: u64 = 5000;
pub const MAX_STEPS: usize = 24;
pub const MAX_MACROS: usize = 64;
pub const MAX_PROFILES: usize = 32;
pub const MAX_NAME_CHARS: usize = 40;
pub const MAX_NOTES_CHARS: usize = 600;
pub const DEFAULT_HOLD_MS: u32 = 30;

pub const PROFILE_FORMAT: &str = "deepbind-profile";
pub const PROFILE_VERSION: u32 = 1;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Returns a fresh identifier for a profile or macro.
pub fn new_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Makes sure future identifiers are greater than `id`.
pub fn reserve_ids_above(id: u64) {
    NEXT_ID.fetch_max(id.saturating_add(1), Ordering::Relaxed);
}

// ------------------------------------------------------------------ binds

/// In-game actions that macros refer to by name.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Dodge,
    BasicAttack,
    Feint,
    Crouch,
    FlowState,
}

impl Action {
    pub const ALL: [Action; 5] = [
        Action::Dodge,
        Action::BasicAttack,
        Action::Feint,
        Action::Crouch,
        Action::FlowState,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Dodge => "Dodge",
            Action::BasicAttack => "Basic Attack",
            Action::Feint => "Feint/Cancel",
            Action::Crouch => "Crouch",
            Action::FlowState => "Flow State",
        }
    }
}

/// Keys the game receives, per profile.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct GameBinds {
    pub dodge: Option<Input>,
    pub basic_attack: Option<Input>,
    pub feint: Option<Input>,
    pub crouch: Option<Input>,
    /// Silentheart's Flow State (unbound by default: set it to the game's key).
    pub flow_state: Option<Input>,
    /// Mantra slots 1..=10 (index 0 = slot 1).
    pub mantras: [Option<Input>; MANTRA_SLOTS],
}

impl Default for GameBinds {
    fn default() -> Self {
        let digit = |c: &str| Input::parse(c);
        GameBinds {
            dodge: Some(Input::Key(Key::Q)),
            basic_attack: Some(Input::MOUSE1),
            feint: Some(Input::MOUSE2),
            crouch: Some(Input::Key(Key::LCTRL)),
            flow_state: None,
            mantras: [
                digit("1"),
                digit("2"),
                digit("3"),
                digit("4"),
                digit("5"),
                digit("6"),
                digit("7"),
                digit("8"),
                digit("9"),
                digit("0"),
            ],
        }
    }
}

impl GameBinds {
    pub fn action(&self, a: Action) -> Option<Input> {
        match a {
            Action::Dodge => self.dodge,
            Action::BasicAttack => self.basic_attack,
            Action::Feint => self.feint,
            Action::Crouch => self.crouch,
            Action::FlowState => self.flow_state,
        }
    }

    pub fn set_action(&mut self, a: Action, v: Option<Input>) {
        match a {
            Action::Dodge => self.dodge = v,
            Action::BasicAttack => self.basic_attack = v,
            Action::Feint => self.feint = v,
            Action::Crouch => self.crouch = v,
            Action::FlowState => self.flow_state = v,
        }
    }

    /// Key of mantra slot `slot` (1..=10).
    pub fn mantra(&self, slot: u8) -> Option<Input> {
        let i = (slot as usize).checked_sub(1)?;
        self.mantras.get(i).copied().flatten()
    }

    /// Names of every bind that uses `input` (actions and mantra slots).
    pub fn uses_of(&self, input: Input) -> Vec<String> {
        let mut out: Vec<String> = Action::ALL
            .iter()
            .filter(|a| self.action(**a) == Some(input))
            .map(|a| a.label().to_string())
            .collect();
        for (i, m) in self.mantras.iter().enumerate() {
            if *m == Some(input) {
                out.push(format!("Mantra slot {}", i + 1));
            }
        }
        out
    }

    /// Warnings about binds shared by several actions or slots.
    pub fn warnings(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let all = Action::ALL
            .iter()
            .filter_map(|a| self.action(*a))
            .chain(self.mantras.iter().flatten().copied());
        for input in all {
            if seen.insert(input) {
                let uses = self.uses_of(input);
                if uses.len() > 1 {
                    out.push(format!(
                        "{} is bound to {}.",
                        input.label(),
                        uses.join(" and ")
                    ));
                }
            }
        }
        out
    }
}

/// Pause and emergency-stop hotkeys (global commands).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlobalHotkeys {
    pub pause: Hotkey,
    pub emergency: Hotkey,
}

impl Default for GlobalHotkeys {
    fn default() -> Self {
        GlobalHotkeys {
            pause: Hotkey::plain(Input::Key(Key::F8)),
            emergency: Hotkey::plain(Input::Key(Key::F12)),
        }
    }
}

impl GlobalHotkeys {
    /// Name of the global command that would fire for `hk` instead of a
    /// macro (global commands match whenever their modifiers are held).
    pub fn conflict(&self, hk: Hotkey) -> Option<&'static str> {
        if self.emergency.matches_subset(hk.mods(), hk.input()) {
            Some("Emergency stop")
        } else if self.pause.matches_subset(hk.mods(), hk.input()) {
            Some("Pause")
        } else {
            None
        }
    }
}

// ------------------------------------------------------------------ steps

/// What a step presses.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// A game bind (follows the profile's Game binds).
    Action(Action),
    /// The key of the macro's mantra slot.
    Mantra,
    /// A literal key or button, independent of Game binds.
    Key(Input),
}

impl Target {
    pub fn label(self) -> String {
        match self {
            Target::Action(a) => a.label().to_string(),
            Target::Mantra => "Mantra slot".to_string(),
            Target::Key(i) => i.label(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepKind {
    /// Press and release (keys).
    Tap,
    /// Press and keep held until a Release step.
    Press,
    /// Release something pressed by an earlier Press step.
    Release,
    /// Press and release (mouse buttons; same behaviour as Tap).
    Click,
    /// Wait a number of milliseconds.
    Wait,
}

impl StepKind {
    pub const ALL: [StepKind; 5] = [
        StepKind::Tap,
        StepKind::Press,
        StepKind::Release,
        StepKind::Click,
        StepKind::Wait,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StepKind::Tap => "Tap",
            StepKind::Press => "Press",
            StepKind::Release => "Release",
            StepKind::Click => "Click",
            StepKind::Wait => "Wait",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            StepKind::Tap => "Press and release, held for the given time",
            StepKind::Press => "Press and keep held until a Release step",
            StepKind::Release => "Release something held by an earlier Press step",
            StepKind::Click => "Click a button (press, hold, release)",
            StepKind::Wait => "Wait before the next step",
        }
    }

    pub fn has_target(self) -> bool {
        self != StepKind::Wait
    }

    pub fn has_ms(self) -> bool {
        matches!(self, StepKind::Tap | StepKind::Click | StepKind::Wait)
    }

    /// Allowed millisecond range for this kind.
    pub fn ms_range(self) -> (u32, u32) {
        match self {
            StepKind::Wait => (WAIT_MIN_MS, WAIT_MAX_MS),
            StepKind::Tap | StepKind::Click => (0, HOLD_MAX_MS),
            StepKind::Press | StepKind::Release => (0, 0),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// Hold time (Tap/Click) or wait time (Wait), in milliseconds.
    #[serde(default)]
    pub ms: u32,
}

impl Step {
    pub fn tap(t: Target, hold: u32) -> Step {
        Step {
            kind: StepKind::Tap,
            target: Some(t),
            ms: hold,
        }
    }
    pub fn click(t: Target, hold: u32) -> Step {
        Step {
            kind: StepKind::Click,
            target: Some(t),
            ms: hold,
        }
    }
    pub fn press(t: Target) -> Step {
        Step {
            kind: StepKind::Press,
            target: Some(t),
            ms: 0,
        }
    }
    pub fn release(t: Target) -> Step {
        Step {
            kind: StepKind::Release,
            target: Some(t),
            ms: 0,
        }
    }
    pub fn wait(ms: u32) -> Step {
        Step {
            kind: StepKind::Wait,
            target: None,
            ms,
        }
    }

    /// Changes the kind, keeping the target and adapting the duration.
    pub fn with_kind(self, kind: StepKind) -> Step {
        let ms = match kind {
            StepKind::Wait if self.kind != StepKind::Wait => 50,
            StepKind::Tap | StepKind::Click
                if !self.kind.has_ms() || self.kind == StepKind::Wait =>
            {
                DEFAULT_HOLD_MS
            }
            StepKind::Press | StepKind::Release => 0,
            _ => self.ms,
        };
        let target = if kind.has_target() {
            self.target.or(Some(Target::Action(Action::Dodge)))
        } else {
            None
        };
        Step { kind, target, ms }
    }
}

// -------------------------------------------------------------- templates

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Template {
    RollCancel,
    Uppercut,
    M1Feint,
    MantraFeint,
    M1IntoMantra,
    M1MantraCancel,
    Mayhem,
    RisingStar,
    RollParry,
    FlowState,
    AnkleCutter,
    RelentlessHunt,
}

impl Template {
    /// In menu order: grouped by `group()`.
    pub const ALL: [Template; 12] = [
        Template::RollCancel,
        Template::RollParry,
        Template::Uppercut,
        Template::M1Feint,
        Template::MantraFeint,
        Template::M1IntoMantra,
        Template::M1MantraCancel,
        Template::FlowState,
        Template::Mayhem,
        Template::RisingStar,
        Template::AnkleCutter,
        Template::RelentlessHunt,
    ];

    /// Menu groups, in order.
    pub const GROUPS: [&'static str; 3] = ["Movement & attacks", "Mantras", "Silentheart"];

    pub fn group(self) -> &'static str {
        match self {
            Template::RollCancel | Template::RollParry | Template::Uppercut | Template::M1Feint => {
                Self::GROUPS[0]
            }
            Template::MantraFeint | Template::M1IntoMantra | Template::M1MantraCancel => {
                Self::GROUPS[1]
            }
            Template::FlowState
            | Template::Mayhem
            | Template::RisingStar
            | Template::AnkleCutter
            | Template::RelentlessHunt => Self::GROUPS[2],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Template::RollCancel => "Roll Cancel",
            Template::Uppercut => "Uppercut",
            Template::M1Feint => "M1 Feint",
            Template::MantraFeint => "Mantra Feint",
            Template::M1IntoMantra => "M1 into Mantra",
            Template::M1MantraCancel => "M1 Mantra Cancel",
            Template::Mayhem => "Mayhem",
            Template::RisingStar => "Rising Star",
            Template::RollParry => "Roll Parry",
            Template::FlowState => "Flow State",
            Template::AnkleCutter => "Ankle Cutter",
            Template::RelentlessHunt => "Relentless Hunt",
        }
    }

    pub fn suggested_trigger(self) -> Option<Hotkey> {
        match self {
            Template::RollCancel => Some(Hotkey::plain(Input::MOUSE4)),
            Template::Uppercut => Some(Hotkey::plain(Input::MOUSE5)),
            Template::M1Feint => Hotkey::parse("Shift+Mouse4"),
            _ => None,
        }
    }

    pub fn notes(self) -> &'static str {
        match self {
            Template::RollCancel => {
                "Dodge, then Feint/Cancel during the dodge. The wait is a starting value: adjust it for your weapon, ping and game version."
            }
            Template::Uppercut => {
                "Holds Crouch, taps Basic Attack, then releases Crouch. The waits are starting values."
            }
            Template::M1Feint => {
                "Basic Attack, then Feint/Cancel during the attack wind-up. The wait depends on the weapon and its speed."
            }
            Template::MantraFeint => {
                "Activates the chosen mantra slot, then Feint/Cancel. If casting needs a click in your setup, add a Click step."
            }
            Template::M1IntoMantra => {
                "Basic Attack, then activates the chosen mantra slot during the attack wind-up."
            }
            Template::M1MantraCancel => {
                "Basic Attack, then the chosen mantra slot, then Feint/Cancel. The two waits are independent."
            }
            Template::Mayhem => {
                "Activates Flow State, then Dodge, then Basic Attack at the start of the dodge. Set the Flow State key in Game binds first."
            }
            Template::RisingStar => {
                "Activates Flow State, then holds a literal Ctrl key (separate from your Crouch bind) while tapping Feint/Cancel, then releases it. Change the key in the Press and Release steps. Set the Flow State key in Game binds first. The result depends on the abilities you have unlocked and on your character's state."
            }
            Template::FlowState => {
                "Taps the Flow State bind. Set its key in Game binds first (it starts unbound)."
            }
            Template::AnkleCutter => {
                "Special ground slash while sliding: activates Flow State, holds Crouch to slide, clicks Basic Attack during the slide, then releases Crouch. Use it while sprinting so Crouch starts a slide. Set the Flow State key in Game binds first. The waits are starting values: adjust them for your ping and game version."
            }
            Template::RelentlessHunt => {
                "Gap closer from an aerial attack: activates Flow State, jumps with a literal Space key, clicks Basic Attack in the air (aerial attack), then presses Basic Attack three more times during it. Change the key in the Tap step if your jump bind differs. Set the Flow State key in Game binds first. The waits are starting values: adjust them for your ping and game version."
            }
            Template::RollParry => {
                "Dodge, then taps a literal F key (parry/block) during the dodge. Change the key in the Tap step if your parry bind differs. The wait is a starting value: adjust it for your ping and weapon."
            }
        }
    }

    pub fn steps(self) -> Vec<Step> {
        let dodge = Target::Action(Action::Dodge);
        let m1 = Target::Action(Action::BasicAttack);
        let feint = Target::Action(Action::Feint);
        let crouch = Target::Action(Action::Crouch);
        let flow = Target::Action(Action::FlowState);
        let mantra = Target::Mantra;
        let ctrl = Target::Key(Input::Key(Key::LCTRL));
        let h = DEFAULT_HOLD_MS;
        match self {
            Template::RollCancel => {
                vec![Step::tap(dodge, h), Step::wait(60), Step::click(feint, h)]
            }
            Template::Uppercut => vec![
                Step::press(crouch),
                Step::wait(40),
                Step::click(m1, h),
                Step::wait(40),
                Step::release(crouch),
            ],
            Template::M1Feint => vec![Step::click(m1, h), Step::wait(120), Step::click(feint, h)],
            Template::MantraFeint => {
                vec![Step::tap(mantra, h), Step::wait(150), Step::click(feint, h)]
            }
            Template::M1IntoMantra => {
                vec![Step::click(m1, h), Step::wait(120), Step::tap(mantra, h)]
            }
            Template::M1MantraCancel => vec![
                Step::click(m1, h),
                Step::wait(120),
                Step::tap(mantra, h),
                Step::wait(150),
                Step::click(feint, h),
            ],
            Template::Mayhem => vec![
                Step::tap(flow, h),
                Step::wait(80),
                Step::tap(dodge, h),
                Step::wait(40),
                Step::click(m1, h),
            ],
            Template::RisingStar => vec![
                Step::tap(flow, h),
                Step::wait(80),
                Step::press(ctrl),
                Step::wait(40),
                Step::click(feint, h),
                Step::wait(40),
                Step::release(ctrl),
            ],
            Template::RollParry => vec![
                Step::tap(dodge, h),
                Step::wait(60),
                Step::tap(Target::Key(Input::Key(Key::F)), h),
            ],
            Template::FlowState => vec![Step::tap(flow, h)],
            Template::AnkleCutter => vec![
                Step::tap(flow, h),
                Step::wait(80),
                Step::press(crouch),
                Step::wait(100),
                Step::click(m1, h),
                Step::wait(40),
                Step::release(crouch),
            ],
            Template::RelentlessHunt => vec![
                Step::tap(flow, h),
                Step::wait(80),
                Step::tap(Target::Key(Input::Key(Key::SPACE)), h),
                Step::wait(50),
                Step::click(m1, h),
                Step::wait(200),
                Step::click(m1, h),
                Step::tap(m1, h),
                Step::tap(m1, h),
            ],
        }
    }

    /// New disabled macro from this template, with the suggested trigger.
    pub fn build(self) -> Macro {
        Macro {
            id: new_id(),
            name: self.name().to_string(),
            template: Some(self),
            enabled: false,
            trigger: self.suggested_trigger(),
            pass_through: false,
            mantra_slot: None,
            notes: self.notes().to_string(),
            steps: self.steps(),
        }
    }
}

// ----------------------------------------------------------------- macros

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Macro {
    #[serde(default)]
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub template: Option<Template>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub trigger: Option<Hotkey>,
    /// Whether the original trigger also reaches the game.
    #[serde(default)]
    pub pass_through: bool,
    /// Mantra slot (1..=10) used by "Mantra slot" steps.
    #[serde(default)]
    pub mantra_slot: Option<u8>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

impl Macro {
    pub fn blank() -> Macro {
        Macro {
            id: new_id(),
            name: "New macro".to_string(),
            template: None,
            enabled: false,
            trigger: None,
            pass_through: false,
            mantra_slot: None,
            notes: String::new(),
            steps: vec![Step::tap(Target::Action(Action::Dodge), DEFAULT_HOLD_MS)],
        }
    }

    pub fn uses_mantra(&self) -> bool {
        self.steps.iter().any(|s| s.target == Some(Target::Mantra))
    }

    /// Total duration (holds + waits) in milliseconds.
    pub fn total_ms(&self) -> u64 {
        self.steps
            .iter()
            .filter(|s| s.kind.has_ms())
            .map(|s| s.ms as u64)
            .sum()
    }

    /// Input a target resolves to for this macro.
    pub fn resolve_target(&self, t: Target, binds: &GameBinds) -> Result<Input, String> {
        match t {
            Target::Key(i) => Ok(i),
            Target::Action(a) => binds
                .action(a)
                .ok_or_else(|| format!("{} has no key in Game binds", a.label())),
            Target::Mantra => match self.mantra_slot {
                None => Err("Choose a mantra slot".to_string()),
                Some(s) => binds
                    .mantra(s)
                    .ok_or_else(|| format!("Mantra slot {s} has no key in Game binds")),
            },
        }
    }

    /// One-line summary of the sequence, e.g. "Q → 60 ms → Mouse 2".
    pub fn summary(&self, binds: &GameBinds) -> String {
        if self.steps.is_empty() {
            return "No steps".to_string();
        }
        let name = |t: Option<Target>| match t {
            None => "?".to_string(),
            Some(t) => self
                .resolve_target(t, binds)
                .map(|i| i.label())
                .unwrap_or_else(|_| "?".into()),
        };
        self.steps
            .iter()
            .map(|s| match s.kind {
                StepKind::Tap | StepKind::Click => name(s.target),
                StepKind::Press => format!("hold {}", name(s.target)),
                StepKind::Release => format!("release {}", name(s.target)),
                StepKind::Wait => format!("{} ms", s.ms),
            })
            .collect::<Vec<_>>()
            .join(" → ")
    }

    /// Copy with a new id, no trigger and disabled.
    pub fn duplicate(&self) -> Macro {
        let mut m = self.clone();
        m.id = new_id();
        m.name = truncate_chars(&format!("{} (copy)", self.name), MAX_NAME_CHARS);
        m.trigger = None;
        m.enabled = false;
        m
    }

    /// Copy for another mantra slot ("Mantra Feint (slot 3)").
    pub fn duplicate_for_slot(&self, slot: u8) -> Macro {
        let base = match self.name.rfind(" (slot ") {
            Some(p) if self.name.ends_with(')') => &self.name[..p],
            _ => self.name.as_str(),
        };
        let mut m = self.clone();
        m.id = new_id();
        m.name = truncate_chars(&format!("{base} (slot {slot})"), MAX_NAME_CHARS);
        m.mantra_slot = Some(slot);
        m.trigger = None;
        m.enabled = false;
        m
    }

    /// Restores the template's steps, notes and pass-through. The name,
    /// trigger, mantra slot and switch are kept.
    pub fn reset_to_template(&mut self) -> bool {
        match self.template {
            Some(t) => {
                self.steps = t.steps();
                self.notes = t.notes().to_string();
                self.pass_through = false;
                true
            }
            None => false,
        }
    }
}

// ----------------------------------------------------------------- profiles

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    #[serde(default)]
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub binds: GameBinds,
    #[serde(default)]
    pub macros: Vec<Macro>,
}

impl Profile {
    pub fn new(name: &str, templates: &[Template]) -> Profile {
        Profile {
            id: new_id(),
            name: name.to_string(),
            binds: GameBinds::default(),
            macros: templates.iter().map(|t| t.build()).collect(),
        }
    }

    pub fn macro_by_id(&self, id: u64) -> Option<&Macro> {
        self.macros.iter().find(|m| m.id == id)
    }

    pub fn macro_by_id_mut(&mut self, id: u64) -> Option<&mut Macro> {
        self.macros.iter_mut().find(|m| m.id == id)
    }

    /// Changes a macro's trigger and switch together. An enabled macro takes
    /// precedence over other macros with the same trigger, which keep their binds.
    pub fn set_macro_binding(
        &mut self,
        id: u64,
        trigger: Option<Hotkey>,
        enabled: bool,
        globals: &GlobalHotkeys,
    ) -> Result<Option<String>, String> {
        let index = self
            .macros
            .iter()
            .position(|m| m.id == id)
            .ok_or("Macro no longer exists.")?;
        let mut edited = self.macros[index].clone();
        if let Some(hk) = trigger.filter(|_| enabled || trigger != edited.trigger) {
            if let Some(command) = globals.conflict(hk) {
                return Err(format!(
                    "{} is reserved for the {command} hotkey.",
                    hk.label()
                ));
            }
        }
        edited.trigger = trigger;
        edited.enabled = enabled;
        let mut replaced = None;
        if enabled {
            if let Some(error) = check_macro(self, &edited, globals).first_error() {
                return Err(error);
            }
            for other in self
                .macros
                .iter_mut()
                .filter(|m| m.id != id && m.enabled && m.trigger == trigger)
            {
                other.enabled = false;
                replaced = Some(other.name.clone());
            }
        }
        self.macros[index] = edited;
        Ok(replaced)
    }

    /// Copy with new ids.
    pub fn copy_named(&self, name: &str) -> Profile {
        let mut p = self.clone();
        p.id = new_id();
        p.name = truncate_chars(name, MAX_NAME_CHARS);
        for m in &mut p.macros {
            m.id = new_id();
        }
        p
    }
}

/// Template sequences from earlier versions. A macro still exactly on one
/// of them was never edited, so it gets the current template on load.
fn previous_template_steps(t: Template) -> Vec<Vec<Step>> {
    let dodge = Target::Action(Action::Dodge);
    let m1 = Target::Action(Action::BasicAttack);
    let feint = Target::Action(Action::Feint);
    let ctrl = Target::Key(Input::Key(Key::LCTRL));
    let h = DEFAULT_HOLD_MS;
    match t {
        // Before v1.2.4: without Flow State.
        Template::Mayhem => vec![vec![
            Step::tap(dodge, h),
            Step::wait(40),
            Step::click(m1, h),
        ]],
        Template::RisingStar => vec![vec![
            Step::press(ctrl),
            Step::wait(40),
            Step::click(feint, h),
            Step::wait(40),
            Step::release(ctrl),
        ]],
        // Guessed sequences of v1.2.3 to v1.2.6.
        Template::AnkleCutter => vec![vec![
            Step::tap(dodge, h),
            Step::wait(40),
            Step::press(Target::Action(Action::Crouch)),
            Step::wait(40),
            Step::click(m1, h),
            Step::wait(40),
            Step::release(Target::Action(Action::Crouch)),
        ]],
        Template::RelentlessHunt => vec![
            vec![
                Step::tap(Target::Action(Action::FlowState), h),
                Step::wait(80),
                Step::tap(dodge, h),
                Step::wait(40),
                Step::click(m1, h),
            ],
            // v1.2.6.
            vec![
                Step::tap(Target::Action(Action::FlowState), h),
                Step::wait(80),
                Step::tap(Target::Key(Input::Key(Key::SPACE)), h),
                Step::wait(150),
                Step::click(m1, h),
                Step::wait(120),
                Step::click(m1, h),
            ],
            // First tested sequence.
            vec![
                Step::tap(Target::Action(Action::FlowState), h),
                Step::wait(80),
                Step::tap(Target::Key(Input::Key(Key::SPACE)), h),
                Step::wait(50),
                Step::click(m1, h),
                Step::wait(235),
                Step::click(m1, h),
                Step::tap(m1, h),
            ],
        ],
        _ => Vec::new(),
    }
}

/// Brings unedited template macros up to date with their template.
pub fn upgrade_templates(p: &mut Profile) -> Vec<String> {
    let mut notes = Vec::new();
    for m in &mut p.macros {
        let Some(t) = m.template else { continue };
        if previous_template_steps(t).contains(&m.steps) {
            m.steps = t.steps();
            m.notes = t.notes().to_string();
            notes.push(format!(
                "\"{}\" in profile \"{}\" was updated to the current {} template.",
                m.name,
                p.name,
                t.name()
            ));
        }
    }
    notes
}

/// The two profiles created on first start (all macros off).
pub fn default_profiles() -> Vec<Profile> {
    use Template::*;
    vec![
        Profile::new(
            "PvP",
            &[
                RollCancel,
                Uppercut,
                M1Feint,
                MantraFeint,
                M1IntoMantra,
                M1MantraCancel,
            ],
        ),
        Profile::new(
            "Silentheart",
            &[
                RollCancel,
                Uppercut,
                M1Feint,
                Mayhem,
                RisingStar,
                FlowState,
                AnkleCutter,
                RelentlessHunt,
            ],
        ),
    ]
}

// --------------------------------------------------------------- validation

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    /// 0-based step index the issue refers to.
    pub step: Option<usize>,
    pub text: String,
}

impl Issue {
    fn error(step: Option<usize>, text: impl Into<String>) -> Issue {
        Issue {
            severity: Severity::Error,
            step,
            text: text.into(),
        }
    }
    fn warning(step: Option<usize>, text: impl Into<String>) -> Issue {
        Issue {
            severity: Severity::Warning,
            step,
            text: text.into(),
        }
    }

    /// Text prefixed with the 1-based step number when relevant.
    pub fn display(&self) -> String {
        match self.step {
            Some(i) => format!("Step {}: {}", i + 1, self.text),
            None => self.text.clone(),
        }
    }
}

/// Result of checking a macro.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub issues: Vec<Issue>,
    /// Resolved operations, when the sequence itself is valid.
    pub ops: Option<Vec<Op>>,
}

impl Check {
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| i.severity == Severity::Error)
    }
    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
    }
    pub fn has_errors(&self) -> bool {
        self.errors().next().is_some()
    }
    pub fn first_error(&self) -> Option<String> {
        self.errors().next().map(Issue::display)
    }
}

/// Validates and resolves the sequence of `m` (ignoring its trigger).
pub fn check_sequence(m: &Macro, binds: &GameBinds) -> Check {
    let mut issues = Vec::new();
    let mut ops = Vec::new();
    if m.steps.is_empty() {
        issues.push(Issue::error(None, "Add at least one step."));
    }
    if m.steps.len() > MAX_STEPS {
        issues.push(Issue::error(
            None,
            format!("Too many steps (maximum {MAX_STEPS})."),
        ));
    }
    if let Some(s) = m.mantra_slot {
        if !(1..=MANTRA_SLOTS as u8).contains(&s) {
            issues.push(Issue::error(None, "Invalid mantra slot."));
        }
    }
    if m.uses_mantra() && m.mantra_slot.is_none() {
        issues.push(Issue::error(None, "Choose a mantra slot"));
    }
    let mut pressed: Vec<Input> = Vec::new();
    for (i, s) in m.steps.iter().enumerate() {
        let at = Some(i);
        let (lo, hi) = s.kind.ms_range();
        if s.kind.has_ms() && !(lo..=hi).contains(&s.ms) {
            let what = if s.kind == StepKind::Wait {
                "wait"
            } else {
                "hold"
            };
            issues.push(Issue::error(
                at,
                format!("{what} must be between {lo} and {hi} ms."),
            ));
        }
        if s.kind == StepKind::Wait {
            ops.push(Op::Delay(s.ms));
            if i + 1 == m.steps.len() && m.steps.len() > 1 {
                issues.push(Issue::warning(
                    at,
                    "the last step is a wait; it only delays the end.",
                ));
            }
            continue;
        }
        let Some(target) = s.target else {
            issues.push(Issue::error(at, "choose what to press."));
            continue;
        };
        let input = match m.resolve_target(target, binds) {
            Ok(input) => input,
            Err(e) => {
                // "Choose a mantra slot" is reported once above.
                if !(target == Target::Mantra && m.mantra_slot.is_none()) {
                    issues.push(Issue::error(at, format!("{e}.")));
                }
                continue;
            }
        };
        let held = pressed.contains(&input);
        match s.kind {
            StepKind::Tap | StepKind::Click => {
                if held {
                    issues.push(Issue::error(
                        at,
                        format!(
                            "{} is held by an earlier Press step; release it first.",
                            input.label()
                        ),
                    ));
                }
                ops.push(Op::Down(input));
                if s.ms > 0 {
                    ops.push(Op::Delay(s.ms));
                }
                ops.push(Op::Up(input));
            }
            StepKind::Press => {
                if held {
                    issues.push(Issue::error(
                        at,
                        format!("{} is already pressed by an earlier step.", input.label()),
                    ));
                } else {
                    pressed.push(input);
                }
                ops.push(Op::Down(input));
            }
            StepKind::Release => {
                if held {
                    pressed.retain(|p| *p != input);
                } else {
                    issues.push(Issue::error(
                        at,
                        format!(
                            "{} is released but no earlier step pressed it.",
                            input.label()
                        ),
                    ));
                }
                ops.push(Op::Up(input));
            }
            StepKind::Wait => unreachable!("handled above"),
        }
    }
    for p in pressed {
        issues.push(Issue::error(
            None,
            format!(
                "{} is still pressed at the end; add a Release step.",
                p.label()
            ),
        ));
    }
    let total = m.total_ms();
    if total > TOTAL_MAX_MS {
        issues.push(Issue::error(
            None,
            format!("Total duration is {total} ms; the maximum is {TOTAL_MAX_MS} ms."),
        ));
    }
    let ok = !issues.iter().any(|i| i.severity == Severity::Error);
    Check {
        issues,
        ops: ok.then_some(ops),
    }
}

/// Full check of a macro inside its profile: sequence + trigger.
pub fn check_macro(p: &Profile, m: &Macro, globals: &GlobalHotkeys) -> Check {
    let mut check = check_sequence(m, &p.binds);
    match m.trigger {
        None => check.issues.push(Issue::error(None, "Assign a trigger.")),
        Some(hk) => {
            if let Some(g) = globals.conflict(hk) {
                check.issues.push(Issue::error(
                    None,
                    format!("Trigger {} conflicts with the {g} hotkey.", hk.label()),
                ));
            }
            if hk.input() == Input::MOUSE1 || hk.input() == Input::MOUSE2 {
                check.issues.push(Issue::warning(
                    None,
                    format!(
                        "{} is a main mouse button: in the game window its normal clicks become this macro{}.",
                        hk.input().label(),
                        if m.pass_through { "" } else { " and never reach the game" }
                    ),
                ));
            }
            let uses = p.binds.uses_of(hk.input());
            if !uses.is_empty() && !m.pass_through {
                check.issues.push(Issue::warning(
                    None,
                    format!(
                        "{} is also your in-game {} bind; the game will not receive it while this macro is on.",
                        hk.input().label(),
                        uses.join(" / ")
                    ),
                ));
            }
        }
    }
    if check.has_errors() {
        check.ops = None;
    }
    check
}

/// Macro ready for the engine, if it passes every check (the enabled flag
/// is not considered).
pub fn arm(p: &Profile, m: &Macro, globals: &GlobalHotkeys) -> Result<ArmedMacro, Check> {
    let check = check_macro(p, m, globals);
    match check.ops.clone() {
        Some(ops) => Ok(ArmedMacro {
            id: m.id,
            name: m.name.clone(),
            trigger: m.trigger,
            pass_through: m.pass_through,
            ops,
        }),
        None => Err(check),
    }
}

/// Macro for a Test-mode Preview: only the sequence must be valid.
pub fn preview(m: &Macro, binds: &GameBinds) -> Result<ArmedMacro, Check> {
    let check = check_sequence(m, binds);
    match check.ops.clone() {
        Some(ops) => Ok(ArmedMacro {
            id: m.id,
            name: m.name.clone(),
            trigger: m.trigger,
            pass_through: m.pass_through,
            ops,
        }),
        None => Err(check),
    }
}

/// Engine configuration for a profile: enabled macros that pass every check.
pub fn engine_config(p: &Profile, globals: &GlobalHotkeys) -> EngineConfig {
    let mut triggers = HashSet::new();
    EngineConfig {
        profile_id: p.id,
        macros: p
            .macros
            .iter()
            .filter(|m| m.enabled)
            .filter_map(|m| arm(p, m, globals).ok())
            .filter(|m| triggers.insert(m.trigger))
            .collect(),
        pause: globals.pause,
        emergency: globals.emergency,
    }
}

/// Checks a new pause/emergency hotkey. `other` is the other global command.
pub fn check_global_hotkey(hk: Hotkey, other: Hotkey, profiles: &[Profile]) -> Result<(), String> {
    if hk.input() == Input::MOUSE1 || hk.input() == Input::MOUSE2 {
        return Err("Mouse 1 and Mouse 2 cannot be used for global commands.".into());
    }
    if hk.input().modifier().is_some() {
        return Err("Use a key or button other than Ctrl, Shift or Alt alone.".into());
    }
    if hk.matches_subset(other.mods(), other.input()) || other.matches_subset(hk.mods(), hk.input())
    {
        return Err(format!(
            "{} overlaps with the other global command ({}).",
            hk.label(),
            other.label()
        ));
    }
    for p in profiles {
        for m in &p.macros {
            if let Some(t) = m.trigger {
                if hk.matches_subset(t.mods(), t.input()) {
                    return Err(format!(
                        "{} would block the trigger of \"{}\" in profile \"{}\". Change that trigger first.",
                        hk.label(),
                        m.name,
                        p.name
                    ));
                }
            }
        }
    }
    Ok(())
}

// -------------------------------------------------------- sanitize / import

pub fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn clean_name(s: &str, fallback: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control()).collect();
    let t = truncate_chars(t.trim(), MAX_NAME_CHARS);
    let t = t.trim().to_string();
    if t.is_empty() {
        fallback.to_string()
    } else {
        t
    }
}

/// Data-level problems of a profile (independent of whether macros are
/// complete). Used to reject imported files.
pub fn data_errors(p: &Profile) -> Vec<String> {
    let mut e = Vec::new();
    if p.name.trim().is_empty() {
        e.push("The profile has no name.".to_string());
    }
    if p.name.chars().count() > MAX_NAME_CHARS {
        e.push(format!(
            "The profile name is longer than {MAX_NAME_CHARS} characters."
        ));
    }
    if p.macros.len() > MAX_MACROS {
        e.push(format!("More than {MAX_MACROS} macros."));
    }
    for m in &p.macros {
        let n = if m.name.trim().is_empty() {
            "(unnamed)"
        } else {
            m.name.as_str()
        };
        if m.name.trim().is_empty() || m.name.chars().count() > MAX_NAME_CHARS {
            e.push(format!("Macro \"{n}\": invalid name."));
        }
        if m.notes.chars().count() > MAX_NOTES_CHARS {
            e.push(format!("Macro \"{n}\": notes are too long."));
        }
        if m.steps.len() > MAX_STEPS {
            e.push(format!("Macro \"{n}\": more than {MAX_STEPS} steps."));
        }
        if let Some(s) = m.mantra_slot {
            if !(1..=MANTRA_SLOTS as u8).contains(&s) {
                e.push(format!("Macro \"{n}\": mantra slot {s} does not exist."));
            }
        }
        for (i, s) in m.steps.iter().enumerate() {
            let (lo, hi) = s.kind.ms_range();
            if s.kind.has_ms() && !(lo..=hi).contains(&s.ms) {
                e.push(format!(
                    "Macro \"{n}\", step {}: {} ms is out of range ({lo}–{hi}).",
                    i + 1,
                    s.ms
                ));
            }
            if !s.kind.has_ms() && s.ms != 0 {
                e.push(format!(
                    "Macro \"{n}\", step {}: unexpected duration.",
                    i + 1
                ));
            }
            if s.kind == StepKind::Wait && s.target.is_some() {
                e.push(format!(
                    "Macro \"{n}\", step {}: a Wait cannot have a target.",
                    i + 1
                ));
            }
        }
    }
    e
}

/// Repairs a profile loaded from disk. Returns human-readable notes about
/// every change.
pub fn sanitize_profile(p: &mut Profile, globals: &GlobalHotkeys) -> Vec<String> {
    let mut notes = Vec::new();
    p.name = clean_name(&p.name, "Profile");
    if p.id == 0 {
        p.id = new_id();
    }
    if p.macros.len() > MAX_MACROS {
        p.macros.truncate(MAX_MACROS);
        notes.push(format!(
            "Profile \"{}\": extra macros were removed.",
            p.name
        ));
    }
    let mut ids = HashSet::new();
    for m in &mut p.macros {
        if m.id == 0 || !ids.insert(m.id) {
            m.id = new_id();
            ids.insert(m.id);
        }
        m.name = clean_name(&m.name, "Macro");
        m.notes = truncate_chars(&m.notes, MAX_NOTES_CHARS);
        if m.steps.len() > MAX_STEPS {
            m.steps.truncate(MAX_STEPS);
            notes.push(format!("\"{}\": extra steps were removed.", m.name));
        }
        for s in &mut m.steps {
            let (lo, hi) = s.kind.ms_range();
            s.ms = s.ms.clamp(lo, hi);
            if !s.kind.has_target() {
                s.target = None;
            }
        }
        if m.mantra_slot
            .is_some_and(|s| !(1..=MANTRA_SLOTS as u8).contains(&s))
        {
            m.mantra_slot = None;
        }
        if let Some(t) = m.trigger {
            if let Some(g) = globals.conflict(t) {
                notes.push(format!(
                    "\"{}\": trigger {} was removed because it conflicts with the {g} hotkey.",
                    m.name,
                    t.label()
                ));
                m.trigger = None;
            }
        }
    }
    reserve_ids_above(p.id);
    for m in &p.macros {
        reserve_ids_above(m.id);
    }
    // Keep the first valid enabled macro for each trigger in profile order.
    let snapshot = p.clone();
    let mut triggers = HashSet::new();
    for m in p.macros.iter_mut().filter(|m| m.enabled) {
        let error = check_macro(&snapshot, m, globals)
            .first_error()
            .or_else(|| {
                let trigger = m.trigger?;
                (!triggers.insert(trigger))
                    .then(|| format!("another enabled macro uses {}.", trigger.label()))
            });
        if let Some(error) = error {
            m.enabled = false;
            notes.push(format!("\"{}\" was switched off: {error}", m.name));
        }
    }
    notes
}

#[derive(Serialize, Deserialize)]
struct ProfileFile {
    format: String,
    version: u32,
    profile: Profile,
}

/// Serialises a profile for export.
pub fn export_profile(p: &Profile) -> String {
    let file = ProfileFile {
        format: PROFILE_FORMAT.to_string(),
        version: PROFILE_VERSION,
        profile: p.clone(),
    };
    serde_json::to_string_pretty(&file).expect("profile serialises")
}

/// Parses and validates an exported profile. Imported profiles get new ids,
/// a unique name and every macro switched off. Triggers that conflict with
/// the global commands are removed (reported in the returned notes).
pub fn import_profile(
    json: &str,
    globals: &GlobalHotkeys,
    existing_names: &[&str],
) -> Result<(Profile, Vec<String>), String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("The file is not valid JSON ({e})."))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(PROFILE_FORMAT) {
        return Err("This is not a Deepbind profile file.".into());
    }
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if v == PROFILE_VERSION as u64 => {}
        Some(v) => return Err(format!("Unsupported profile version {v}.")),
        None => return Err("The profile file has no version.".into()),
    }
    let file: ProfileFile =
        serde_json::from_value(value).map_err(|e| format!("The profile is invalid: {e}."))?;
    let mut p = file.profile;
    let errors = data_errors(&p);
    if !errors.is_empty() {
        return Err(format!(
            "The profile was not imported:\n{}",
            errors.join("\n")
        ));
    }
    let mut notes = Vec::new();
    p.id = new_id();
    for m in &mut p.macros {
        m.id = new_id();
        m.enabled = false;
        if let Some(t) = m.trigger {
            if let Some(g) = globals.conflict(t) {
                notes.push(format!(
                    "\"{}\": trigger {} removed (conflicts with the {g} hotkey).",
                    m.name,
                    t.label()
                ));
                m.trigger = None;
            }
        }
    }
    p.name = unique_name(p.name.trim(), existing_names);
    Ok((p, notes))
}

/// `base`, or `base (2)`, `base (3)`, … if the name is taken.
pub fn unique_name(base: &str, existing: &[&str]) -> String {
    let base = clean_name(base, "Profile");
    let taken = |n: &str| existing.iter().any(|e| e.eq_ignore_ascii_case(n));
    if !taken(&base) {
        return base;
    }
    for i in 2.. {
        let suffix = format!(" ({i})");
        let keep = MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
        let candidate = format!("{}{suffix}", truncate_chars(&base, keep));
        if !taken(&candidate) {
            return candidate;
        }
    }
    unreachable!("an unused name always exists")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Mods;

    fn pvp() -> Profile {
        default_profiles().remove(0)
    }

    fn by_name<'a>(p: &'a Profile, name: &str) -> &'a Macro {
        p.macros.iter().find(|m| m.name == name).unwrap()
    }

    #[test]
    fn default_profiles_match_the_spec() {
        let ps = default_profiles();
        let names = |p: &Profile| p.macros.iter().map(|m| m.name.clone()).collect::<Vec<_>>();
        assert_eq!(ps[0].name, "PvP");
        assert_eq!(
            names(&ps[0]),
            [
                "Roll Cancel",
                "Uppercut",
                "M1 Feint",
                "Mantra Feint",
                "M1 into Mantra",
                "M1 Mantra Cancel"
            ]
        );
        assert_eq!(ps[1].name, "Silentheart");
        assert_eq!(
            names(&ps[1]),
            [
                "Roll Cancel",
                "Uppercut",
                "M1 Feint",
                "Mayhem",
                "Rising Star",
                "Flow State",
                "Ankle Cutter",
                "Relentless Hunt"
            ]
        );
        for p in &ps {
            assert!(p.macros.iter().all(|m| !m.enabled), "everything starts off");
            assert_eq!(p.binds.dodge, Some(Input::Key(Key::Q)));
            assert_eq!(p.binds.basic_attack, Some(Input::MOUSE1));
            assert_eq!(p.binds.feint, Some(Input::MOUSE2));
            assert_eq!(p.binds.crouch, Some(Input::Key(Key::LCTRL)));
            assert_eq!(p.binds.mantra(1), Input::parse("1"));
            assert_eq!(p.binds.mantra(10), Input::parse("0"));
        }
        let p = &ps[0];
        assert_eq!(
            by_name(p, "Roll Cancel").trigger,
            Some(Hotkey::plain(Input::MOUSE4))
        );
        assert_eq!(
            by_name(p, "Uppercut").trigger,
            Some(Hotkey::plain(Input::MOUSE5))
        );
        assert_eq!(
            by_name(p, "M1 Feint").trigger,
            Some(Hotkey::new(Mods::SHIFT, Input::MOUSE4))
        );
        assert_eq!(by_name(p, "Mantra Feint").trigger, None);
    }

    #[test]
    fn every_template_resolves_except_missing_mantra_slot() {
        let binds = GameBinds {
            flow_state: Some(Input::Key(Key::F)),
            ..GameBinds::default()
        };
        for t in Template::ALL {
            let mut m = t.build();
            let c = check_sequence(&m, &binds);
            if m.uses_mantra() {
                assert_eq!(
                    c.first_error().as_deref(),
                    Some("Choose a mantra slot"),
                    "{t:?}"
                );
                m.mantra_slot = Some(3);
                assert!(!check_sequence(&m, &binds).has_errors(), "{t:?}");
            } else {
                assert!(!c.has_errors(), "{t:?}: {:?}", c.issues);
            }
        }
    }

    #[test]
    fn roll_cancel_resolves_to_dodge_and_feint_binds() {
        let p = pvp();
        let m = by_name(&p, "Roll Cancel");
        let ops = check_sequence(m, &p.binds).ops.unwrap();
        let q = Input::Key(Key::Q);
        assert_eq!(
            ops,
            vec![
                Op::Down(q),
                Op::Delay(30),
                Op::Up(q),
                Op::Delay(60),
                Op::Down(Input::MOUSE2),
                Op::Delay(30),
                Op::Up(Input::MOUSE2)
            ]
        );
        assert_eq!(m.summary(&p.binds), "Q → 60 ms → Mouse 2");
        let mut binds = p.binds.clone();
        binds.dodge = Some(Input::Key(Key::E));
        assert_eq!(m.summary(&binds), "E → 60 ms → Mouse 2");
    }

    #[test]
    fn rising_star_uses_literal_ctrl_not_crouch() {
        let binds = GameBinds {
            crouch: Some(Input::Key(Key::Q)),
            ..Default::default()
        };
        let m = Template::RisingStar.build();
        let binds = GameBinds {
            flow_state: Some(Input::Key(Key::F)),
            ..binds
        };
        let ops = check_sequence(&m, &binds).ops.unwrap();
        assert!(ops.contains(&Op::Down(Input::Key(Key::LCTRL))));
        assert!(!ops.contains(&Op::Down(Input::Key(Key::Q))));
        assert!(m.notes.contains("abilities"));
    }

    #[test]
    fn unedited_old_templates_are_upgraded() {
        let mut p = default_profiles().remove(1);
        for m in &mut p.macros {
            if let Some(old) = m.template.and_then(|t| previous_template_steps(t).pop()) {
                m.steps = old;
            }
        }
        // An edited old Rising Star is left alone.
        let rs = p
            .macros
            .iter_mut()
            .find(|m| m.name == "Rising Star")
            .unwrap();
        rs.steps[1] = Step::wait(50);
        let edited = rs.steps.clone();
        let notes = upgrade_templates(&mut p);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert_eq!(
            by_name(&p, "Ankle Cutter").steps,
            Template::AnkleCutter.steps()
        );
        assert_eq!(
            by_name(&p, "Relentless Hunt").steps,
            Template::RelentlessHunt.steps()
        );
        assert_eq!(by_name(&p, "Mayhem").steps, Template::Mayhem.steps());
        assert_eq!(by_name(&p, "Rising Star").steps, edited);
        assert!(upgrade_templates(&mut p).is_empty(), "runs once");
    }

    #[test]
    fn template_sequences_are_distinct() {
        for (i, a) in Template::ALL.iter().enumerate() {
            for b in &Template::ALL[i + 1..] {
                assert_ne!(a.steps(), b.steps(), "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn templates_are_listed_by_group() {
        let groups: Vec<_> = Template::ALL.iter().map(|t| t.group()).collect();
        let mut seen = Vec::new();
        for g in &groups {
            if seen.last() != Some(g) {
                assert!(!seen.contains(g), "{g} is split in the menu");
                seen.push(*g);
            }
        }
        assert_eq!(seen, Template::GROUPS);
    }

    #[test]
    fn flow_state_needs_its_bind() {
        let mut binds = GameBinds::default();
        let m = Template::RelentlessHunt.build();
        assert!(
            check_sequence(&m, &binds).has_errors(),
            "unbound by default"
        );
        binds.flow_state = Some(Input::Key(Key::F));
        let ops = check_sequence(&m, &binds).ops.unwrap();
        assert_eq!(ops[0], Op::Down(Input::Key(Key::F)));
    }

    #[test]
    fn sequence_errors_are_reported() {
        let binds = GameBinds::default();
        let ctrl = Target::Key(Input::Key(Key::LCTRL));
        let mut m = Macro::blank();
        m.steps = vec![Step::press(ctrl), Step::press(ctrl)];
        let c = check_sequence(&m, &binds);
        let texts: Vec<String> = c.errors().map(Issue::display).collect();
        assert!(
            texts.iter().any(|t| t.contains("already pressed")),
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("still pressed at the end")),
            "{texts:?}"
        );

        m.steps = vec![Step::release(ctrl)];
        assert!(check_sequence(&m, &binds)
            .first_error()
            .unwrap()
            .contains("no earlier step pressed it"));

        m.steps = vec![Step::wait(0)];
        assert!(check_sequence(&m, &binds)
            .first_error()
            .unwrap()
            .contains("between 1 and 2000"));

        m.steps = vec![Step::wait(2000), Step::wait(2000), Step::wait(1500)];
        assert!(check_sequence(&m, &binds)
            .first_error()
            .unwrap()
            .contains("maximum is 5000"));

        m.steps = vec![Step {
            kind: StepKind::Tap,
            target: None,
            ms: 10,
        }];
        assert!(check_sequence(&m, &binds)
            .first_error()
            .unwrap()
            .contains("choose what to press"));

        let mut unbound = binds.clone();
        unbound.dodge = None;
        m.steps = vec![Step::tap(Target::Action(Action::Dodge), 10)];
        assert!(check_sequence(&m, &unbound)
            .first_error()
            .unwrap()
            .contains("Dodge has no key"));

        m.steps = vec![];
        assert!(check_sequence(&m, &binds).has_errors());
    }

    #[test]
    fn trigger_conflicts_and_warnings() {
        let mut p = pvp();
        let g = GlobalHotkeys::default();
        let up = by_name(&p, "Uppercut").id;
        // Global command conflicts (subset rule).
        p.macro_by_id_mut(up).unwrap().trigger = Hotkey::parse("Shift+F8");
        assert!(check_macro(&p, p.macro_by_id(up).unwrap(), &g)
            .first_error()
            .unwrap()
            .contains("Pause"));
        // Mouse 1 trigger: warning only.
        p.macro_by_id_mut(up).unwrap().trigger = Some(Hotkey::plain(Input::MOUSE1));
        let c = check_macro(&p, p.macro_by_id(up).unwrap(), &g);
        assert!(!c.has_errors());
        assert!(c.warnings().count() >= 1);
        // No trigger.
        p.macro_by_id_mut(up).unwrap().trigger = None;
        assert!(check_macro(&p, p.macro_by_id(up).unwrap(), &g).has_errors());
    }

    #[test]
    fn engine_config_contains_only_enabled_valid_macros() {
        let mut p = pvp();
        let g = GlobalHotkeys::default();
        assert!(engine_config(&p, &g).macros.is_empty());
        for m in &mut p.macros {
            m.enabled = true;
        }
        // Mantra macros have no slot / trigger: not armed.
        let names: Vec<String> = engine_config(&p, &g)
            .macros
            .into_iter()
            .map(|m| m.name)
            .collect();
        assert_eq!(names, ["Roll Cancel", "Uppercut", "M1 Feint"]);
    }

    #[test]
    fn duplicate_for_slot_and_reset() {
        let mut m = Template::MantraFeint.build();
        m.mantra_slot = Some(1);
        let d = m.duplicate_for_slot(4);
        assert_eq!(d.name, "Mantra Feint (slot 4)");
        assert_eq!(d.mantra_slot, Some(4));
        assert!(d.trigger.is_none() && !d.enabled);
        assert_ne!(d.id, m.id);
        assert_eq!(d.duplicate_for_slot(5).name, "Mantra Feint (slot 5)");
        let mut e = d.clone();
        e.steps.clear();
        assert!(e.reset_to_template());
        assert_eq!(e.steps, Template::MantraFeint.steps());
        assert_eq!(e.mantra_slot, Some(4));
    }

    #[test]
    fn global_hotkey_rules() {
        let ps = default_profiles();
        let f12 = Hotkey::plain(Input::Key(Key::F12));
        assert!(check_global_hotkey(Hotkey::plain(Input::Key(Key::F24)), f12, &ps).is_ok());
        assert!(check_global_hotkey(Hotkey::plain(Input::MOUSE1), f12, &ps).is_err());
        assert!(check_global_hotkey(Hotkey::plain(Input::Key(Key::LCTRL)), f12, &ps).is_err());
        assert!(check_global_hotkey(
            Hotkey::new(crate::input::Mods::SHIFT, Input::Key(Key::F12)),
            f12,
            &ps
        )
        .is_err());
        let err = check_global_hotkey(Hotkey::plain(Input::MOUSE4), f12, &ps).unwrap_err();
        assert!(err.contains("Roll Cancel"), "{err}");
    }

    #[test]
    fn export_import_round_trip_disables_macros() {
        let mut p = pvp();
        p.macros[0].enabled = true;
        p.macros[1].trigger = p.macros[0].trigger;
        p.binds.dodge = Some(Input::Key(Key::E));
        let json = export_profile(&p);
        let (q, notes) = import_profile(&json, &GlobalHotkeys::default(), &["PvP"]).unwrap();
        assert!(notes.is_empty());
        assert_eq!(q.name, "PvP (2)");
        assert_ne!(q.id, p.id);
        assert_eq!(q.binds.dodge, Some(Input::Key(Key::E)));
        assert_eq!(q.macros.len(), p.macros.len());
        assert!(q.macros.iter().all(|m| !m.enabled));
        assert!(q
            .macros
            .iter()
            .zip(&p.macros)
            .all(|(a, b)| a.id != b.id && a.steps == b.steps && a.trigger == b.trigger));
    }

    #[test]
    fn import_rejects_invalid_data() {
        let g = GlobalHotkeys::default();
        assert!(import_profile("{", &g, &[]).is_err());
        assert!(import_profile(r#"{"format":"other","version":1}"#, &g, &[]).is_err());
        let mut p = pvp();
        p.macros[0].steps[1].ms = 99_999;
        let err = import_profile(&export_profile(&p), &g, &[]).unwrap_err();
        assert!(err.contains("out of range"), "{err}");
        let json = export_profile(&pvp()).replace("\"Mouse4\"", "\"Mouse9\"");
        assert!(import_profile(&json, &g, &[]).is_err());
        // Global conflicts are removed with a note, not rejected.
        let mut p = pvp();
        p.macros[3].trigger = Hotkey::parse("F12");
        let (q, notes) = import_profile(&export_profile(&p), &g, &[]).unwrap();
        assert_eq!(q.macros[3].trigger, None);
        assert_eq!(notes.len(), 1);
    }

    #[test]
    fn sanitize_repairs_bad_data() {
        let g = GlobalHotkeys::default();
        let mut p = pvp();
        p.name = "   ".into();
        p.macros[0].steps[1].ms = 0; // wait below minimum
        p.macros[0].enabled = true;
        p.macros[1].enabled = true;
        p.macros[1].trigger = p.macros[0].trigger;
        p.macros[2].mantra_slot = Some(42);
        p.macros[3].enabled = true; // no slot / trigger
        let dup_id = p.macros[0].id;
        p.macros[4].id = dup_id;
        let notes = sanitize_profile(&mut p, &g);
        assert_eq!(p.name, "Profile");
        assert_eq!(p.macros[0].steps[1].ms, WAIT_MIN_MS);
        assert_eq!(p.macros[1].trigger, p.macros[0].trigger);
        assert!(p.macros[0].enabled);
        assert!(!p.macros[1].enabled);
        assert_eq!(p.macros[2].mantra_slot, None);
        assert!(!p.macros[3].enabled);
        assert_ne!(p.macros[4].id, p.macros[0].id);
        assert!(notes.len() >= 2, "{notes:?}");
    }

    #[test]
    fn step_kind_changes_keep_target() {
        let s = Step::tap(Target::Action(Action::Feint), 30);
        let p = s.with_kind(StepKind::Press);
        assert_eq!(p.target, s.target);
        assert_eq!(p.ms, 0);
        let w = p.with_kind(StepKind::Wait);
        assert_eq!(w.target, None);
        assert_eq!(w.ms, 50);
        let c = w.with_kind(StepKind::Click);
        assert_eq!(c.ms, DEFAULT_HOLD_MS);
        assert!(c.target.is_some());
    }

    #[test]
    fn bind_warnings_detect_shared_keys() {
        let mut b = GameBinds::default();
        assert!(b.warnings().is_empty());
        b.crouch = Some(Input::Key(Key::Q));
        assert_eq!(b.warnings().len(), 1);
    }
}
