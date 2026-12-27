//! The player's options, declared, validated and written with the shared `settings-core` and kept
//! in the [`crate::store`].

use crate::store::{self, Kept};
use settings_core::{
    ApplyMode, PreservedEntries, SettingDefinition, SettingId, SettingKind, SettingScope,
    SettingValue, SettingsRegistry, SettingsState, export_scope_json, import_scope_json,
};

/// An option with steps that a button walks through; [`Setting::ALL`] are the ones in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Volume,
    /// How much of the way the stick has to go for all of the steering.
    Stick,
    /// How much farther the view opens with speed.
    Rush,
    HudSize,
    /// Which of the paints the car wears.
    Paint,
    /// 1 if no tour has to be opened by the one before.
    Open,
}

impl Setting {
    pub const ALL: [Self; 4] = [Self::Volume, Self::Stick, Self::Rush, Self::HudSize];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Volume => "Sound",
            Self::Stick => "Quickness of the stick",
            Self::Rush => "Rush of speed in the view",
            Self::HudSize => "Size of the panels",
            Self::Paint => "Paint",
            Self::Open => "Tours",
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Volume => "audio.master_volume",
            Self::Stick => "input.stick_gain",
            Self::Rush => "camera.rush",
            Self::HudSize => "hud.size",
            Self::Paint => "car.paint",
            Self::Open => "tours.open",
        }
    }

    /// Least, most, default and step, in percent.
    const fn range(self) -> (i64, i64, i64, i64) {
        match self {
            Self::Volume => (0, 100, 70, 10),
            Self::Stick => (60, 200, 100, 20),
            Self::Rush => (0, 150, 100, 25),
            Self::HudSize => (80, 130, 100, 10),
            Self::Paint => (0, crate::kit::SKINS.len() as i64 - 1, 0, 1),
            Self::Open => (0, 1, 0, 1),
        }
    }

    fn id(self) -> SettingId {
        SettingId::new(self.key()).expect("a valid setting id")
    }
}

pub struct Settings {
    registry: SettingsRegistry,
    state: SettingsState,
    preserved: PreservedEntries,
    /// Whether changes are kept; offscreen runs neither read nor write the player's.
    kept: bool,
}

impl Settings {
    /// The options as they were left, or the defaults for a run that keeps nothing.
    pub fn open(kept: bool) -> Self {
        let mut registry = SettingsRegistry::new();
        for setting in Setting::ALL
            .into_iter()
            .chain([Setting::Paint, Setting::Open])
        {
            let (min, max, default, _) = setting.range();
            registry
                .register(SettingDefinition {
                    id: setting.id(),
                    kind: SettingKind::Integer { min, max },
                    default: SettingValue::Integer(default),
                    scope: SettingScope::User,
                    apply_mode: ApplyMode::Immediate,
                    availability: None,
                })
                .expect("the options are well formed");
        }
        let mut this = Self {
            registry,
            state: SettingsState::new(),
            preserved: PreservedEntries::new(SettingScope::User).expect("a persistent scope"),
            kept,
        };
        if let Some(json) = kept.then(|| store::read(Kept::Options)).flatten() {
            match import_scope_json(&this.registry, SettingScope::User, &json) {
                Ok(report) => {
                    if let Err(error) = this.state.merge_from(&this.registry, &report.state) {
                        crate::log(&format!("options: {error}"));
                    }
                    this.preserved = report.preserved_entries;
                }
                Err(error) => crate::log(&format!("options are unreadable: {error}")),
            }
        }
        this
    }

    /// The value, mostly in percent.
    pub fn percent(&self, setting: Setting) -> i64 {
        match self.state.effective_value(&self.registry, &setting.id()) {
            Some(SettingValue::Integer(value)) => *value,
            _ => setting.range().2,
        }
    }

    pub fn share(&self, setting: Setting) -> f32 {
        self.percent(setting) as f32 / 100.0
    }

    /// Walks `steps` through the values and writes the options down.
    pub fn step(&mut self, setting: Setting, steps: i64) {
        let (min, max, _, step) = setting.range();
        let value = (self.percent(setting) + steps * step).clamp(min, max);
        let set = self
            .state
            .set(&self.registry, &setting.id(), SettingValue::Integer(value));
        if let Err(error) = set {
            crate::log(&format!("options: {error}"));
        }
        if !self.kept {
            return;
        }
        match export_scope_json(
            &self.registry,
            &self.state,
            SettingScope::User,
            &self.preserved,
        ) {
            Ok(json) => {
                if let Err(error) = store::write(Kept::Options, &json) {
                    crate::log(&format!("options: {error}"));
                }
            }
            Err(error) => crate::log(&format!("options: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_walk_within_their_range() {
        let mut settings = Settings::open(false);
        assert_eq!(settings.percent(Setting::Volume), 70);
        settings.step(Setting::Volume, 9);
        assert_eq!(settings.percent(Setting::Volume), 100);
        settings.step(Setting::Volume, -1);
        assert_eq!(settings.percent(Setting::Volume), 90);
    }
}
