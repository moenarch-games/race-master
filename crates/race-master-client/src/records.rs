//! The player's best run on each track, kept between sessions as the controls of every tick. A run
//! of an older version of the game is refused when it is wanted: it would not come out the same.

use crate::store::{self, Kept};
use race_master_sim::replay::{Recording, Refusal};
use race_master_sim::series::SERIES;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// So many tracks' runs are kept; the ones not driven for the longest go first.
const MOST: usize = 200;

struct Best {
    /// In ticks.
    time: u32,
    /// 0 for none, up to 3 for gold and 4 for the pilot.
    medal: usize,
    /// Counts up with every new best.
    order: u64,
    /// [`Recording::to_bytes`].
    run: Vec<u8>,
}

pub struct Records {
    best: HashMap<u64, Best>,
    /// Whether they are written down; offscreen runs neither read nor write the player's.
    kept: bool,
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes().chunks(2);
    digits
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

impl Records {
    pub fn open(kept: bool) -> Self {
        let text = kept.then(|| store::read(Kept::Times)).flatten();
        Self {
            best: text.map(|text| read(&text)).unwrap_or_default(),
            kept,
        }
    }

    /// The best time on a track, for lists; none of an older version.
    pub fn time(&self, track: u64) -> Option<u32> {
        Some(self.run(track).ok()??.time)
    }

    /// The best run on a track.
    ///
    /// # Errors
    ///
    /// Why the stored one cannot be driven.
    pub fn run(&self, track: u64) -> Result<Option<Recording>, Refusal> {
        let Some(best) = self.best.get(&track) else {
            return Ok(None);
        };
        let recording = Recording::from_bytes(&best.run)?;
        if recording.track != track {
            return Err(Refusal::OtherTrack);
        }
        Ok(Some(recording))
    }

    /// Takes a run of the player's; whether it is the best on its track.
    pub fn take(&mut self, recording: &Recording, medal: usize) -> bool {
        // One of another version is no measure.
        if let Ok(Some(best)) = self.run(recording.track)
            && best.time <= recording.time
        {
            return false;
        }
        let order = 1 + self.best.values().map(|best| best.order).max().unwrap_or(0);
        self.best.insert(
            recording.track,
            Best {
                time: recording.time,
                medal,
                order,
                run: recording.to_bytes(),
            },
        );
        while self.best.len() > MOST {
            // The tours count with those of the series.
            let series: Vec<u64> = SERIES.iter().map(|e| e.track().fingerprint()).collect();
            let others = self
                .best
                .iter()
                .filter(|(track, _)| !series.contains(track));
            let oldest = others.min_by_key(|(_, best)| best.order);
            let oldest = *oldest.expect("the series is shorter").0;
            self.best.remove(&oldest);
        }
        self.write();
        true
    }

    fn write(&self) {
        if !self.kept {
            return;
        }
        let tracks: Map<String, Value> = self
            .best
            .iter()
            .map(|(track, best)| {
                let value = json!({
                    "time": best.time,
                    "medal": best.medal,
                    "order": best.order,
                    "run": hex(&best.run),
                });
                (format!("{track:016x}"), value)
            })
            .collect();
        let text = json!({ "tracks": tracks }).to_string();
        if let Err(error) = store::write(Kept::Times, &text) {
            crate::log(&format!("times: {error}"));
        }
    }
}

fn read(text: &str) -> HashMap<u64, Best> {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    let tracks = value["tracks"].as_object();
    let entry = |(track, value): (&String, &Value)| {
        let best = Best {
            time: u32::try_from(value["time"].as_u64()?).ok()?,
            medal: usize::try_from(value["medal"].as_u64()?).ok()?.min(4),
            order: value["order"].as_u64()?,
            run: unhex(value["run"].as_str()?)?,
        };
        Some((u64::from_str_radix(track, 16).ok()?, best))
    };
    tracks.into_iter().flatten().filter_map(entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::car::Controls;

    fn recording(time: u32) -> Recording {
        Recording {
            track: 77,
            controls: vec![Controls::new(0.0, 1.0, 0.0); time as usize],
            time,
            splits: vec![time / 2],
        }
    }

    #[test]
    fn only_a_better_run_is_kept() {
        let mut records = Records::open(false);
        assert!(records.take(&recording(900), 1));
        assert!(!records.take(&recording(950), 1));
        assert!(records.take(&recording(800), 2));
        assert_eq!(records.time(77), Some(800));
        assert_eq!(records.run(77).unwrap().unwrap(), recording(800));
    }

    #[test]
    fn a_run_of_another_version_is_refused_and_then_replaced() {
        let mut records = Records::open(false);
        records.take(&recording(800), 2);
        // The version stands right behind the magic.
        records.best.get_mut(&77).unwrap().run[4] ^= 0x55;
        assert_eq!(records.run(77), Err(Refusal::OtherVersion));
        assert_eq!(records.time(77), None);
        assert!(records.take(&recording(900), 1));
        assert_eq!(records.run(77).unwrap().unwrap().time, 900);
    }

    #[test]
    fn the_series_is_never_forgotten() {
        let mut records = Records::open(false);
        let first = SERIES[0].track().fingerprint();
        for track in std::iter::once(first).chain(1..=MOST as u64 + 5) {
            records.take(
                &Recording {
                    track,
                    ..recording(9)
                },
                1,
            );
        }
        assert_eq!(records.best.len(), MOST);
        assert_eq!((records.time(first), records.time(1)), (Some(9), None));
    }

    #[test]
    fn what_is_written_is_read_again() {
        assert_eq!(unhex(&hex(&[0, 255, 16])), Some(vec![0, 255, 16]));
        let run = hex(&recording(5).to_bytes());
        let text = json!({ "tracks": { "000000000000004d":
            { "time": 5, "medal": 3, "order": 1, "run": run }, "x": {} } });
        let read = read(&text.to_string());
        assert_eq!((read.len(), read[&77].time), (1, 5));
    }
}
