//! The sounds through game-audio's director: kira natively, Web Audio in the browser. The clips are
//! generated tones and noise.
//!
//! The engine is a row of looping tones a fifth of an octave or so apart, of which the one nearest
//! to the engine's speed sounds and fades into its neighbour: the director cannot bend a voice's
//! pitch while it plays (game-audio#28).

use game_audio::{AudioSettings, CueEvent, Director, DirectorConfig, SoundManifest};
use race_master_sim::car::Pad;
use race_master_sim::run::Event;
use render_engine::glam::Vec3;
use serde_json::{Value, json};

/// The engine's tones (Hz).
const NOTES: usize = 14;
const LOWEST: f32 = 52.0;
const HIGHEST: f32 = 236.0;
/// Top speed of each gear (m/s): the car has none, but the ear wants them.
const GEARS: [f32; 6] = [14.0, 26.0, 40.0, 56.0, 74.0, 100.0];

fn note(index: usize) -> f32 {
    LOWEST * (HIGHEST / LOWEST).powf(index as f32 / (NOTES - 1) as f32)
}

fn manifest() -> String {
    let tone = |id: &str, hz: f32, ms: u32, wave: &str, loud: f32| {
        json!({ "id": id, "source": { "tone":
            { "frequency_hz": hz, "duration_ms": ms, "waveform": wave, "amplitude": loud } } })
    };
    let mut clips = vec![
        tone("wind", 900.0, 1500, "noise", 0.4),
        tone("skid", 2100.0, 700, "noise", 0.4),
        tone("gravel", 300.0, 900, "noise", 0.5),
        tone("thud", 74.0, 170, "noise", 0.8),
        tone("knock", 140.0, 110, "noise", 0.8),
        tone("pad", 440.0, 420, "saw", 0.3),
        tone("go", 523.0, 130, "sine", 0.5),
        tone("split", 659.0, 170, "sine", 0.5),
        tone("split_high", 988.0, 260, "sine", 0.4),
        tone("back", 247.0, 160, "sine", 0.5),
        tone("miss", 116.0, 420, "saw", 0.3),
        tone("won", 523.0, 700, "sine", 0.5),
        tone("won_mid", 659.0, 900, "sine", 0.4),
        tone("won_high", 784.0, 1200, "sine", 0.4),
    ];
    let one = |kind: &str, clip: &str, gain: f32| {
        json!({ "kind": kind, "clips": [clip], "max_voices": 2, "gain_db": gain,
            "pitch_jitter": 0.02, "cooldown_ms": 60 })
    };
    let hum = |kind: &str, clip: &str, gain: f32, fade: u32| {
        json!({ "kind": kind, "clips": [clip], "loop": true, "fade_ms": fade,
            "gain_db": gain, "priority": 60, "max_voices": 1 })
    };
    let mut cues = vec![
        hum("wind", "wind", -25.0, 500),
        hum("skid", "skid", -23.0, 120),
        hum("gravel", "gravel", -17.0, 120),
        one("land", "thud", -5.0),
        one("hit", "knock", -6.0),
        one("pad", "pad", -12.0),
        one("go", "go", -10.0),
        one("split", "split", -8.0),
        one("split.high", "split_high", -10.0),
        one("back", "back", -10.0),
        one("miss", "miss", -10.0),
        one("won", "won", -8.0),
        one("won.mid", "won_mid", -9.0),
        one("won.high", "won_high", -10.0),
    ];
    for i in 0..NOTES {
        // A whole number of waves, or the loop would click.
        let hz = note(i);
        let ms = ((hz * 0.4).round() / hz * 1000.0).round() as u32;
        let hz = (hz * 0.4).round() * 1000.0 / ms as f32;
        clips.push(tone(&format!("engine{i}"), hz, ms, "saw", 0.4));
        cues.push(hum(&format!("engine{i}"), &format!("engine{i}"), -19.0, 90));
    }
    Value::to_string(&json!({ "clips": clips, "cues": cues }))
}

#[cfg(not(target_arch = "wasm32"))]
type Output = Option<game_audio::KiraBackend>;
#[cfg(target_arch = "wasm32")]
type Output = game_audio::WebAudioBackend;

/// What the car sounds like now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hum {
    /// m/s.
    pub speed: f32,
    pub throttle: f32,
    /// How fast tyres scrub over tarmac and dirt (m/s).
    pub skid: f32,
    pub gravel: f32,
    pub flying: bool,
}

pub struct Sounds {
    director: Director,
    output: Output,
    volume: f32,
    cues: u64,
    engine: Option<usize>,
    /// How fast the engine turns, 0 to 1.
    revs: f32,
}

/// How fast the engine would turn at `speed`, 0 to 1.
fn revs(speed: f32) -> f32 {
    let gear = GEARS.iter().position(|&top| speed < top);
    let gear = gear.unwrap_or(GEARS.len() - 1);
    let from = if gear == 0 {
        0.0
    } else {
        GEARS[gear - 1] * 0.45
    };
    ((speed - from) / (GEARS[gear] - from)).clamp(0.0, 1.0)
}

impl Sounds {
    pub fn new() -> Self {
        let manifest = SoundManifest::from_json(&manifest()).expect("the sound manifest parses");
        #[cfg(not(target_arch = "wasm32"))]
        let output = game_audio::KiraBackend::new()
            .inspect_err(|error| eprintln!("audio unavailable: {error}"))
            .ok();
        #[cfg(target_arch = "wasm32")]
        let output = game_audio::WebAudioBackend::new("");
        Self {
            director: Director::new(manifest, DirectorConfig::default()),
            output,
            volume: 1.0,
            cues: 0,
            engine: None,
            revs: 0.0,
        }
    }

    /// The whole sound's loudness, 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        if (self.volume - volume).abs() > 1e-4 {
            self.volume = volume;
            self.director.apply_settings(AudioSettings {
                master: volume,
                ..AudioSettings::default()
            });
        }
    }

    /// Call from a user gesture: the browser starts audio only after one.
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.output.unlock();
    }

    fn cue(&mut self, kind: &str, now_ms: f64) {
        self.cues += 1;
        let event = CueEvent::new(format!("{kind}:{}", self.cues), kind);
        self.director.trigger(&event, now_ms);
    }

    pub fn event(&mut self, event: Event, now_ms: f64) {
        let kinds: &[&str] = match event {
            Event::Go => &["go"],
            Event::Split(..) => &["split", "split.high"],
            Event::Missing(_) => &["miss"],
            Event::Finished(_) => &["won", "won.mid", "won.high"],
            Event::PutBack => &["back"],
            Event::Hit(blow) if blow > 2.0 => &["hit"],
            Event::Landed(_) => &["land"],
            Event::Boost => &["pad"],
            // Only half beside it may have been meant.
            Event::Missed(Pad::Askew) => &["miss"],
            Event::Hit(_) | Event::Missed(_) => &[],
        };
        for kind in kinds {
            self.cue(kind, now_ms);
        }
    }

    /// Keeps the car's own sounds going; `None` when there is none to hear.
    pub fn hum(&mut self, hum: Option<Hum>, seconds: f32, now_ms: f64) {
        let now = hum.unwrap_or_default();
        let wanted = 0.06 + 0.88 * revs(now.speed) + 0.06 * now.throttle;
        let wanted = if now.flying { wanted.max(0.9) } else { wanted };
        self.revs += (wanted - self.revs) * (1.0 - (-14.0 * seconds).exp());
        let place = self.revs * (NOTES - 1) as f32;
        // It holds on to a note a little beyond the middle to the next.
        let held = self.engine.filter(|&i| (place - i as f32).abs() < 0.65);
        let engine = hum.map(|_| held.unwrap_or(place.round() as usize).min(NOTES - 1));
        if engine != self.engine {
            if let Some(old) = self.engine {
                self.director.stop_key(&format!("engine{old}"));
            }
            self.engine = engine;
        }
        if let Some(i) = engine {
            self.keep(&format!("engine{i}"), true, now_ms);
        }
        self.keep("wind", now.speed > 30.0, now_ms);
        self.keep("skid", now.skid > 4.0, now_ms);
        self.keep("gravel", now.gravel > 2.0, now_ms);
    }

    fn keep(&mut self, kind: &str, on: bool, now_ms: f64) {
        if on {
            // One that sounds already stays as it is.
            self.director.trigger(&CueEvent::new(kind, kind), now_ms);
        } else {
            self.director.stop_key(kind);
        }
    }

    /// Plays what is due, heard from the camera.
    pub fn pump(&mut self, eye: Vec3, right: Vec3) {
        self.director.set_listener(eye.to_array(), right.to_array());
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(output) = &mut self.output {
            self.director.pump(output);
        } else {
            self.director.drain();
        }
        #[cfg(target_arch = "wasm32")]
        self.director.pump(&mut self.output);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_holds_and_the_engine_rises_through_its_gears() {
        SoundManifest::from_json(&manifest()).unwrap();
        assert!(revs(0.0) < 0.01 && revs(13.9) > 0.95);
        // A gear up, it turns slower.
        assert!(revs(14.1) < revs(13.9) - 0.2);
        assert!((revs(200.0) - 1.0).abs() < 1e-6);
    }
}
