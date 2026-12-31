//! Keys and gamepad buttons over the shared `input-bindings` runtime: the catalog of actions with
//! its default strokes, the player's own bindings on top, held actions and presses out. The stick
//! steers and the triggers accelerate and brake by degrees.

use crate::gamepad;
use input_bindings_core::{
    ActionDefinition, ActionRegistry, AnalogActionKind, AnalogInputController, AnalogValue,
    Binding, DeviceClass, DeviceStroke, GamepadAnalogBinding, GamepadAnalogPoller, GamepadAxes,
    GamepadPoller, GamepadSnapshot, InputRuntime, InputRuntimeOptions, InputStroke, KeyMatch,
    KeyStroke, Modifiers, Profile, RepeatPolicy, RuntimeActionPhase, RuntimeDecision,
    SemanticControlState, WhenExpr, profile_from_bindings,
};
use winit::keyboard::KeyCode;

pub const LEFT: &str = "drive.left";
pub const RIGHT: &str = "drive.right";
pub const FASTER: &str = "drive.accelerate";
pub const BRAKE: &str = "drive.brake";
pub const RESTART: &str = "run.restart";
pub const BACK: &str = "run.checkpoint";
pub const CAMERA: &str = "view.camera";
pub const GHOST: &str = "view.ghost";
pub const NEXT: &str = "track.next";
pub const MENU: &str = "menu.toggle";
/// Between driving a track and building it.
pub const BUILD: &str = "mode.build";
/// The axes of both sticks: the first one steers.
const STICKS: [&str; 4] = ["stick.x", "stick.y", "stick.turn", "stick.tilt"];

pub const LAY: &str = "build.lay";
pub const UNLAY: &str = "build.unlay";
pub const UNDO: &str = "build.undo";
pub const REDO: &str = "build.redo";
pub const PREVIOUS: &str = "piece.previous";
pub const FOLLOWING: &str = "piece.following";
pub const ROW_UP: &str = "piece.up";
pub const ROW_DOWN: &str = "piece.down";
pub const TURN_LEFT: &str = "piece.turn-left";
pub const TURN_RIGHT: &str = "piece.turn-right";
pub const MIRROR: &str = "piece.mirror";
pub const RAISE: &str = "piece.raise";
pub const LOWER: &str = "piece.lower";
pub const SURFACE: &str = "piece.surface";
pub const RAILS: &str = "piece.rails";
pub const REMOVE: &str = "build.remove";
pub const COPY: &str = "build.copy";
pub const MOVE: &str = "build.move";
pub const STRETCH: &str = "build.stretch";
pub const NEXT_END: &str = "build.next-end";
pub const HERE: &str = "mode.drive-here";
pub const ABOVE: &str = "look.above";
pub const SIDE: &str = "look.side";
pub const TO_END: &str = "look.end";
pub const NORTH: &str = "look.forward";
pub const SOUTH: &str = "look.back";
pub const WEST: &str = "look.left";
pub const EAST: &str = "look.right";

/// Name, title, keys and gamepad buttons (as browsers number them) of an action.
type Action = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [u16],
);

/// The actions while driving: name, title, keys, gamepad buttons (as browsers number them). The triggers
/// accelerate and brake as far as they are pulled.
pub const CATALOG: [Action; 11] = [
    (LEFT, "Steer left", &["ArrowLeft", "KeyA"], &[14]),
    (RIGHT, "Steer right", &["ArrowRight", "KeyD"], &[15]),
    (FASTER, "Accelerate, nose up", &["ArrowUp", "KeyW"], &[0]),
    (
        BRAKE,
        "Brake, back up, nose down",
        &["ArrowDown", "KeyS", "Space"],
        &[2],
    ),
    (RESTART, "Start over", &["KeyR", "Delete"], &[1]),
    (BACK, "Back to the checkpoint", &["Enter", "KeyF"], &[3]),
    (CAMERA, "Other view", &["KeyC"], &[5]),
    (GHOST, "Other ghost", &["KeyG"], &[4]),
    (NEXT, "Next track", &["KeyN"], &[8]),
    (MENU, "Menu", &["Escape"], &[9]),
    (BUILD, "Build on this track", &["KeyB"], &[13]),
];

/// The actions while building.
pub const BUILDING: [Action; 31] = [
    (LAY, "Lay the piece", &["Space", "Enter"], &[0]),
    (UNLAY, "Take the last piece off", &["Backspace"], &[1]),
    (UNDO, "Undo", &["KeyZ"], &[2]),
    (REDO, "Do again", &["KeyY"], &[]),
    (BUILD, "Drive", &["KeyB"], &[3]),
    (PREVIOUS, "Piece before", &["ArrowLeft"], &[4]),
    (FOLLOWING, "Next piece", &["ArrowRight"], &[5]),
    (ROW_UP, "Row above", &["ArrowUp"], &[]),
    (ROW_DOWN, "Row below", &["ArrowDown"], &[]),
    (TURN_LEFT, "Turn left", &["KeyQ"], &[14]),
    (TURN_RIGHT, "Turn right", &["KeyE"], &[15]),
    (MIRROR, "The other way round", &["KeyX"], &[]),
    (RAISE, "Higher", &["KeyR"], &[12]),
    (LOWER, "Lower", &["KeyF"], &[13]),
    (SURFACE, "Tarmac, dirt or ice", &["KeyT"], &[]),
    (RAILS, "Rails", &["KeyG"], &[]),
    (REMOVE, "Take out", &["Delete"], &[]),
    (COPY, "Copy", &["KeyC"], &[]),
    (MOVE, "Move", &["KeyM"], &[]),
    (STRETCH, "A stretch by the machine", &["KeyN"], &[10]),
    (NEXT_END, "Other open end", &["Tab"], &[]),
    (HERE, "Drive from here", &["KeyH"], &[]),
    (ABOVE, "From above", &["KeyO"], &[8]),
    (SIDE, "From the side", &["KeyI"], &[]),
    (TO_END, "To the open end", &["KeyP"], &[11]),
    (NORTH, "Look farther ahead", &["KeyW"], &[]),
    (SOUTH, "Look farther back", &["KeyS"], &[]),
    (WEST, "Look farther left", &["KeyA"], &[]),
    (EAST, "Look farther right", &["KeyD"], &[]),
    (MENU, "Let go, menu", &["Escape"], &[9]),
    (NEXT, "Next track", &[], &[]),
];
const LEFT_TRIGGER: usize = 6;
const RIGHT_TRIGGER: usize = 7;
/// A trigger pulled less than this rests.
const TRIGGER_REST: f32 = 0.06;

/// Keys resolve at once; nothing in the catalog waits for a second stroke.
const NO_CLOCK_MS: u64 = 0;

fn key(code: &str) -> InputStroke {
    InputStroke::Keyboard(KeyStroke {
        key: KeyMatch::Physical {
            value: code.to_owned(),
        },
        modifiers: Modifiers::default(),
    })
}

fn button(button: u16) -> InputStroke {
    InputStroke::Device(DeviceStroke::GamepadButton {
        button,
        threshold: 50,
        gamepad: None,
    })
}

fn registry(catalog: &[Action]) -> ActionRegistry {
    let actions = catalog.iter().map(|&(id, title, keys, buttons)| {
        let strokes = keys.iter().map(|code| key(code));
        let strokes = strokes.chain(buttons.iter().map(|&b| button(b)));
        ActionDefinition {
            id: id.to_owned(),
            title: title.to_owned(),
            description: None,
            category_path: vec![id.split('.').next().unwrap_or(id).to_owned()],
            repeat_policy: RepeatPolicy::Never,
            allowed_devices: vec![DeviceClass::Keyboard, DeviceClass::Gamepad],
            defaults: strokes
                .enumerate()
                .map(|(i, stroke)| Binding {
                    id: format!("{id}.{i}"),
                    action: id.to_owned(),
                    sequence: vec![stroke],
                    when: WhenExpr::Always,
                    priority: 0,
                })
                .collect(),
            provenance: None,
        }
    });
    ActionRegistry {
        actions: actions.collect(),
    }
}

pub struct Controls {
    catalog: &'static [Action],
    runtime: InputRuntime,
    held: SemanticControlState,
    pressed: Vec<String>,
    buttons: GamepadPoller,
    sticks: GamepadAnalogPoller,
    analog: AnalogInputController,
    source: gamepad::Source,
    /// Whether gamepads are read: pictures are played by their script alone.
    pub listens: bool,
    /// How far the left and the right trigger are pulled.
    triggers: [f32; 2],
    /// Whether the last thing pressed was on a gamepad: hints name its buttons then.
    pad: bool,
}

impl Controls {
    /// For one of the catalogs, with the player's own bindings.
    pub fn new(catalog: &'static [Action], profile: Option<Profile>) -> Self {
        let registry = registry(catalog);
        let mut runtime =
            InputRuntime::new(registry.clone(), profile, InputRuntimeOptions::default());
        if !runtime.validation_report().valid {
            // Bindings from another time that no longer fit.
            runtime = InputRuntime::new(registry, None, InputRuntimeOptions::default());
        }
        let report = runtime.validation_report();
        assert!(
            report.valid,
            "the catalog is invalid: {:?}",
            report.diagnostics
        );
        let sticks = STICKS
            .iter()
            .zip(0..)
            .map(|(&stick, axis)| GamepadAnalogBinding {
                action: stick.to_owned(),
                gamepad: None,
                deadzone: Some(0.12),
                // Fine near the middle.
                exponent: Some(1.4),
                sensitivity: None,
                axes: GamepadAxes::Scalar { axis },
            });
        let kinds = STICKS.map(|stick| (stick.to_owned(), AnalogActionKind::Axis1D));
        Self {
            catalog,
            buttons: GamepadPoller::new(runtime.effective_bindings()),
            sticks: GamepadAnalogPoller::new(sticks.collect()),
            analog: AnalogInputController::new(kinds).expect("a stick"),
            runtime,
            held: SemanticControlState::new(),
            pressed: Vec::new(),
            source: gamepad::Source::new(),
            listens: true,
            triggers: [0.0; 2],
            pad: false,
        }
    }

    pub fn key(&mut self, code: KeyCode, down: bool, repeat: bool) {
        let stroke = key(&format!("{code:?}"));
        let decisions = if down {
            self.pad = false;
            self.runtime.input_down(stroke, repeat, NO_CLOCK_MS)
        } else {
            self.runtime.input_up(&stroke, NO_CLOCK_MS)
        };
        self.apply(&decisions);
    }

    /// Reads the gamepads; once a frame.
    pub fn poll(&mut self) {
        if self.listens {
            let pads = self.source.read();
            self.read(&pads);
        }
    }

    fn read(&mut self, pads: &[GamepadSnapshot]) {
        let decisions = self.buttons.poll(pads, &mut self.runtime, NO_CLOCK_MS);
        self.pad |= !decisions.is_empty();
        self.apply(&decisions);
        self.triggers = [LEFT_TRIGGER, RIGHT_TRIGGER].map(|trigger| {
            let pulled = pads.iter().filter_map(|pad| pad.buttons.get(trigger));
            let most = pulled.map(|button| button.value as f32).fold(0.0, f32::max);
            ((most - TRIGGER_REST) / (1.0 - TRIGGER_REST)).clamp(0.0, 1.0)
        });
        self.pad |= self.triggers.iter().any(|&pulled| pulled > 0.2);
        match self.sticks.poll(pads, &mut self.analog) {
            Ok(changes) => self.pad |= !changes.is_empty(),
            Err(error) => crate::log(&format!("gamepad: {error}")),
        }
    }

    /// Lets everything go, when the window loses the keyboard.
    pub fn release_all(&mut self) {
        let decision = self.runtime.reset("focusLost");
        self.apply(&[decision]);
    }

    fn apply(&mut self, decisions: &[RuntimeDecision]) {
        self.held.apply_decisions(decisions);
        for dispatch in decisions.iter().flat_map(|decision| &decision.dispatches) {
            if dispatch.phase == RuntimeActionPhase::Press && !dispatch.repeat {
                self.pressed.push(dispatch.action.clone());
            }
        }
    }

    /// The actions pressed since the last call.
    pub fn take_pressed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pressed)
    }

    /// How far a stick is pushed: the left one across and down, then the right one.
    pub fn axis(&self, axis: usize) -> f32 {
        match self.analog.value(STICKS[axis]) {
            Ok(AnalogValue::Axis1D(value)) => value as f32,
            _ => 0.0,
        }
    }

    pub fn held(&self, action: &str) -> bool {
        self.held.is_held(action)
    }

    /// How far the right trigger is pulled more than the left.
    pub fn trigger(&self) -> f32 {
        self.triggers[1] - self.triggers[0]
    }

    /// Steering (right positive, −1 to 1), throttle and brake (0 to 1).
    pub fn drive(&self, stick_gain: f32) -> (f32, f32, f32) {
        let held = |action| f32::from(u8::from(self.held.is_held(action)));
        let stick = self.axis(0) * stick_gain;
        let steer = held(RIGHT) - held(LEFT) + stick;
        let [brake, throttle] = self.triggers;
        (
            steer.clamp(-1.0, 1.0),
            held(FASTER).max(throttle),
            held(BRAKE).max(brake),
        )
    }

    /// What to press for `action`, by its name on the device in use.
    pub fn name_of(&self, action: &str) -> String {
        let strokes = || {
            let bindings = self.runtime.effective_bindings().iter();
            bindings
                .filter(|binding| binding.action == action)
                .filter_map(|binding| binding.sequence.first())
        };
        let pad = strokes().find(|s| matches!(s, InputStroke::Device(_)));
        let key = strokes().find(|s| matches!(s, InputStroke::Keyboard(_)));
        let stroke = if self.pad { pad.or(key) } else { key.or(pad) };
        stroke.map_or_else(|| "–".to_owned(), name)
    }

    /// Gives `action` the key `code` instead of its first one, and takes it from whatever had it.
    pub fn bind(&mut self, action: &str, code: KeyCode) -> Profile {
        let stroke = key(&format!("{code:?}"));
        let mut bindings: Vec<Binding> = self.runtime.effective_bindings().to_vec();
        bindings.retain(|b| b.action == action || b.sequence != [stroke.clone()]);
        let is_key = |b: &&mut Binding| {
            b.action == action && matches!(b.sequence[..], [InputStroke::Keyboard(_)])
        };
        if let Some(binding) = bindings.iter_mut().find(is_key) {
            binding.sequence = vec![stroke];
        } else {
            bindings.push(Binding {
                id: format!("{action}.own"),
                action: action.to_owned(),
                sequence: vec![stroke],
                when: WhenExpr::Always,
                priority: 0,
            });
        }
        let profile = profile_from_bindings(&registry(self.catalog), &bindings, "player");
        self.wear(Some(profile.clone()));
        profile
    }

    /// Back to the default keys.
    pub fn reset(&mut self) {
        self.wear(None);
    }

    fn wear(&mut self, profile: Option<Profile>) {
        let decision = self.runtime.update_profile(profile);
        self.apply(&[decision]);
        self.buttons = GamepadPoller::new(self.runtime.effective_bindings());
    }
}

/// What is written on the key or button.
fn name(stroke: &InputStroke) -> String {
    match stroke {
        InputStroke::Keyboard(KeyStroke {
            key: KeyMatch::Physical { value },
            ..
        }) => match value.as_str() {
            "ArrowLeft" => "Left".to_owned(),
            "ArrowRight" => "Right".to_owned(),
            "ArrowUp" => "Up".to_owned(),
            "ArrowDown" => "Down".to_owned(),
            "Escape" => "Esc".to_owned(),
            "Delete" => "Del".to_owned(),
            "Backspace" => "Back".to_owned(),
            value => value
                .strip_prefix("Key")
                .or_else(|| value.strip_prefix("Digit"))
                .unwrap_or(value)
                .to_owned(),
        },
        InputStroke::Device(DeviceStroke::GamepadButton { button, .. }) => {
            const NAMES: [&str; 16] = [
                "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "Back", "Start", "LS", "RS", "Up",
                "Down", "Left", "Right",
            ];
            NAMES
                .get(usize::from(*button))
                .map_or_else(|| format!("Button {button}"), |&name| name.to_owned())
        }
        _ => "?".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use input_bindings_core::GamepadButton;

    #[test]
    fn keys_and_gamepads_drive() {
        let mut controls = Controls::new(&CATALOG, None);
        controls.key(KeyCode::KeyR, true, false);
        controls.key(KeyCode::KeyR, true, true);
        controls.key(KeyCode::ArrowRight, true, false);
        controls.key(KeyCode::KeyW, true, false);
        assert_eq!(controls.take_pressed(), [RESTART, RIGHT, FASTER]);
        assert_eq!(controls.drive(1.0), (1.0, 1.0, 0.0));
        controls.release_all();
        assert_eq!(controls.drive(1.0), (0.0, 0.0, 0.0));
        assert_eq!(controls.name_of(RESTART), "R");

        let mut buttons = vec![GamepadButton::default(); 16];
        buttons[3].pressed = true;
        buttons[LEFT_TRIGGER].value = 0.03;
        buttons[RIGHT_TRIGGER].value = 0.53;
        let mut pad = GamepadSnapshot {
            index: 0,
            buttons,
            axes: vec![-0.1, 0.0, 0.0, 0.0],
        };
        controls.read(&[pad.clone()]);
        assert_eq!(controls.take_pressed(), [BACK]);
        let (steer, throttle, brake) = controls.drive(1.0);
        assert_eq!((steer, brake), (0.0, 0.0));
        assert!((throttle - 0.5).abs() < 0.01);
        assert_eq!(controls.name_of(RESTART), "B");
        pad.axes[0] = -0.5;
        controls.read(&[pad.clone()]);
        let half = controls.drive(1.0).0;
        assert!((-0.5..-0.2).contains(&half), "{half}");
        pad.axes[0] = -1.0;
        controls.read(&[pad]);
        assert!(controls.drive(1.0).0 < -0.99);
    }

    #[test]
    fn building_has_its_own_keys() {
        let mut controls = Controls::new(&BUILDING, None);
        controls.key(KeyCode::Space, true, false);
        controls.key(KeyCode::KeyW, true, false);
        assert_eq!(controls.take_pressed(), [LAY, NORTH]);
        assert!(controls.held(NORTH) && !controls.held(SOUTH));
        assert_eq!(controls.name_of(UNDO), "Z");
    }

    #[test]
    fn a_key_can_be_given_to_another_action() {
        let mut controls = Controls::new(&CATALOG, None);
        // R was for starting over.
        let profile = controls.bind(CAMERA, KeyCode::KeyR);
        controls.key(KeyCode::KeyR, true, false);
        assert_eq!(controls.take_pressed(), [CAMERA]);
        controls.bind(RESTART, KeyCode::KeyJ);
        assert_eq!(controls.name_of(RESTART), "J");
        // It lasts, and it can be undone.
        let mut later = Controls::new(&CATALOG, Some(profile));
        later.key(KeyCode::KeyR, true, false);
        assert_eq!(later.take_pressed(), [CAMERA]);
        later.reset();
        assert_eq!(later.name_of(RESTART), "R");
    }
}
