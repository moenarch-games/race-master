//! Where gamepads are read, as the snapshots `input-bindings` takes: buttons and axes in the order
//! of the browsers' standard mapping. In a browser that is `navigator.getGamepads()`, on Linux the
//! kernel's joystick devices. `input-bindings` leaves reading to its host; this file goes when it
//! reads devices itself (<https://github.com/moritzbrantner/input-bindings/issues/171>).

pub use place::Source;

#[cfg(target_arch = "wasm32")]
mod place {
    use input_bindings_core::{GamepadButton, GamepadSnapshot};
    use wasm_bindgen::JsCast;

    pub struct Source;

    impl Source {
        pub fn new() -> Self {
            Self
        }

        pub fn read(&mut self) -> Vec<GamepadSnapshot> {
            let pads = web_sys::window().and_then(|w| w.navigator().get_gamepads().ok());
            let pads = pads.iter().flat_map(js_sys::Array::iter);
            pads.filter_map(|pad| pad.dyn_into::<web_sys::Gamepad>().ok())
                .filter(web_sys::Gamepad::connected)
                .map(|pad| GamepadSnapshot {
                    index: u8::try_from(pad.index()).unwrap_or(0),
                    buttons: pad
                        .buttons()
                        .iter()
                        .map(|button| {
                            let button: web_sys::GamepadButton = button.unchecked_into();
                            GamepadButton {
                                value: button.value(),
                                pressed: button.pressed(),
                            }
                        })
                        .collect(),
                    axes: pad.axes().iter().filter_map(|axis| axis.as_f64()).collect(),
                })
                .collect()
        }
    }
}

#[cfg(target_os = "linux")]
mod place {
    use input_bindings_core::{GamepadButton, GamepadSnapshot};
    use std::fs::{File, OpenOptions};
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    /// `O_NONBLOCK` on Linux.
    const NON_BLOCKING: i32 = 0o4000;
    /// How often to look for a gamepad, in reads: about every two seconds.
    const LOOK_EVERY: u32 = 120;

    /// The first joystick device (`/dev/input/js0`), as the kernel's `xpad` driver numbers it.
    pub struct Source {
        file: Option<File>,
        pad: GamepadSnapshot,
        reads: u32,
    }

    impl Source {
        pub fn new() -> Self {
            Self {
                file: None,
                pad: GamepadSnapshot::default(),
                reads: 0,
            }
        }

        pub fn read(&mut self) -> Vec<GamepadSnapshot> {
            if self.file.is_none() {
                if self.reads.is_multiple_of(LOOK_EVERY) {
                    let mut options = OpenOptions::new();
                    options.read(true).custom_flags(NON_BLOCKING);
                    self.file = options.open("/dev/input/js0").ok();
                    self.pad = GamepadSnapshot {
                        index: 0,
                        buttons: vec![GamepadButton::default(); 16],
                        axes: vec![0.0; 4],
                    };
                }
                self.reads = self.reads.wrapping_add(1);
            }
            let Some(file) = &mut self.file else {
                return Vec::new();
            };
            let mut event = [0; 8];
            loop {
                match file.read(&mut event) {
                    Ok(8) => take(&mut self.pad, event),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    _ => {
                        self.file = None;
                        return Vec::new();
                    }
                }
            }
            vec![self.pad.clone()]
        }
    }

    /// Takes over one `js_event`: time, value, type, number.
    pub fn take(pad: &mut GamepadSnapshot, event: [u8; 8]) {
        const BUTTONS: [usize; 11] = [0, 1, 2, 3, 4, 5, 8, 9, 16, 10, 11];
        let value = f64::from(i16::from_le_bytes([event[4], event[5]]));
        let share = (value / 32767.0).clamp(-1.0, 1.0);
        let mut set = |button: usize, value: f64| {
            if let Some(button) = pad.buttons.get_mut(button) {
                *button = GamepadButton {
                    value,
                    pressed: value >= 0.5,
                };
            }
        };
        match (event[6] & 0x7f, event[7]) {
            (1, number) => {
                if let Some(&button) = BUTTONS.get(usize::from(number)) {
                    set(button, value);
                }
            }
            (2, 2) => set(6, f64::midpoint(share, 1.0)),
            (2, 5) => set(7, f64::midpoint(share, 1.0)),
            (2, 6) => {
                set(14, (-share).max(0.0));
                set(15, share.max(0.0));
            }
            (2, 7) => {
                set(12, (-share).max(0.0));
                set(13, share.max(0.0));
            }
            (2, axis @ (0 | 1)) => pad.axes[usize::from(axis)] = share,
            (2, axis @ (3 | 4)) => pad.axes[usize::from(axis) - 1] = share,
            _ => {}
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn joystick_events_become_the_standard_mapping() {
            let mut pad = GamepadSnapshot {
                index: 0,
                buttons: vec![GamepadButton::default(); 16],
                axes: vec![0.0; 4],
            };
            let event = |value: i16, kind, number| {
                let [a, b] = value.to_le_bytes();
                [0, 0, 0, 0, a, b, kind, number]
            };
            // The start button, the pad's left and the right stick up; then the initial state's flag.
            take(&mut pad, event(1, 1, 7));
            take(&mut pad, event(-32767, 2, 6));
            take(&mut pad, event(-32767, 2, 4));
            take(&mut pad, event(0, 0x81, 7));
            assert!(!pad.buttons[9].pressed && pad.buttons[14].pressed && !pad.buttons[15].pressed);
            assert_eq!(pad.axes, [0.0, 0.0, 0.0, -1.0]);
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "linux")))]
mod place {
    use input_bindings_core::GamepadSnapshot;

    /// Other systems have no gamepads here yet; the page has, in their browsers.
    pub struct Source;

    impl Source {
        pub fn new() -> Self {
            Self
        }

        pub fn read(&mut self) -> Vec<GamepadSnapshot> {
            Vec::new()
        }
    }
}
