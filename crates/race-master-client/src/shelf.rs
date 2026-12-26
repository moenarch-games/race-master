//! The player's own tracks, kept between sessions: each with its name, its text and the best run on
//! it. Whatever cannot be read is kept as it is and not shown, never thrown away.

use crate::records::{hex, unhex};
use crate::store::{self, Kept};
use race_master_sim::replay::Recording;
use race_master_sim::track::Track;
use serde_json::{Value, json};

/// The longest name, in letters.
pub const LONGEST: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub name: String,
    /// [`Track::to_text`].
    pub text: String,
    /// The best run on it, [`Recording::to_bytes`], and what it was worth. It may have been driven
    /// on another state of the track or by an older version; then it does not count, and is only
    /// replaced by the next one.
    pub run: Vec<u8>,
    pub medal: usize,
}

impl Entry {
    /// The best run on the track as it is.
    pub fn best(&self, track: u64) -> Option<Recording> {
        let run = Recording::from_bytes(&self.run).ok()?;
        (run.track == track).then_some(run)
    }
}

pub struct Shelf {
    entries: Vec<Entry>,
    /// Entries of a form this version does not know.
    strange: Vec<Value>,
    kept: bool,
}

/// `name` as it can be written and drawn.
pub fn tidy(name: &str) -> String {
    let drawn = |c: &char| !c.is_control() && crate::ui::FONT.lookup_glyph_index(*c) != 0;
    let name: String = name.chars().filter(drawn).take(LONGEST).collect();
    name.trim().to_owned()
}

impl Shelf {
    pub fn open(kept: bool) -> Self {
        let text = kept.then(|| store::read(Kept::Tracks)).flatten();
        let (entries, strange) = text.map(|text| read(&text)).unwrap_or_default();
        Self {
            entries,
            strange,
            kept,
        }
    }

    /// The last one worked on first.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = &Entry> + ExactSizeIterator {
        self.entries.iter().rev()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// A number no track has.
    pub fn number(&self) -> u64 {
        1 + self.entries.iter().map(|e| e.id).max().unwrap_or(0)
    }

    /// `wanted`, or with a number behind it if a track has that name.
    pub fn name(&self, wanted: &str) -> String {
        let wanted = tidy(wanted);
        let wanted = if wanted.is_empty() {
            "My track".to_owned()
        } else {
            wanted
        };
        let taken = |name: &str| self.entries.iter().any(|entry| entry.name == name);
        if !taken(&wanted) {
            return wanted;
        }
        let stem: String = wanted.chars().take(LONGEST - 4).collect();
        let names = (2..).map(|number| format!("{} {number}", stem.trim_end()));
        names
            .into_iter()
            .find(|name| !taken(name))
            .unwrap_or(wanted)
    }

    /// Puts a track there, or its new state in its place, at the front.
    ///
    /// # Errors
    ///
    /// If it could not be written down; it stays for this session.
    pub fn put(&mut self, id: u64, name: &str, track: &Track) -> Result<(), String> {
        let at = self.entries.iter().position(|entry| entry.id == id);
        let before = at.map(|at| self.entries.remove(at));
        let (run, medal) = before.map_or((Vec::new(), 0), |entry| (entry.run, entry.medal));
        self.entries.push(Entry {
            id,
            name: name.to_owned(),
            text: track.to_text(),
            run,
            medal,
        });
        self.write()
    }

    /// Keeps a run on the track as it is, if it is the best one or worth more now.
    ///
    /// # Errors
    ///
    /// As [`Self::put`].
    pub fn take(&mut self, id: u64, run: &Recording, medal: usize) -> Result<bool, String> {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return Ok(false);
        };
        let best = entry.best(run.track);
        if best.is_some_and(|best| best.time < run.time || best == *run && entry.medal == medal) {
            return Ok(false);
        }
        entry.run = run.to_bytes();
        entry.medal = medal;
        self.write().map(|()| true)
    }

    /// # Errors
    ///
    /// As [`Self::put`].
    pub fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            name.clone_into(&mut entry.name);
        }
        self.write()
    }

    /// Another one like it.
    ///
    /// # Errors
    ///
    /// As [`Self::put`].
    pub fn double(&mut self, id: u64) -> Result<(), String> {
        let Some(entry) = self.get(id).cloned() else {
            return Ok(());
        };
        let entry = Entry {
            id: self.number(),
            name: self.name(&entry.name),
            ..entry
        };
        self.entries.push(entry);
        self.write()
    }

    /// # Errors
    ///
    /// As [`Self::put`].
    pub fn remove(&mut self, id: u64) -> Result<(), String> {
        self.entries.retain(|entry| entry.id != id);
        self.write()
    }

    fn write(&self) -> Result<(), String> {
        if !self.kept {
            return Ok(());
        }
        store::write(Kept::Tracks, &written(&self.entries, &self.strange))
    }
}

fn written(entries: &[Entry], strange: &[Value]) -> String {
    let entries = entries.iter().map(|entry| {
        json!({
            "id": entry.id,
            "name": entry.name,
            "text": entry.text,
            "medal": entry.medal,
            "run": hex(&entry.run),
        })
    });
    let all: Vec<Value> = entries.chain(strange.iter().cloned()).collect();
    json!({ "version": 1, "tracks": all }).to_string()
}

fn read(text: &str) -> (Vec<Entry>, Vec<Value>) {
    let value: Value = serde_json::from_str(text).unwrap_or_default();
    let entry = |value: &Value| {
        let text = value["text"].as_str()?;
        Track::from_text(text).ok()?;
        Some(Entry {
            id: value["id"].as_u64()?,
            name: tidy(value["name"].as_str()?),
            text: text.to_owned(),
            run: value["run"].as_str().and_then(unhex).unwrap_or_default(),
            medal: value["medal"].as_u64().map_or(0, |medal| medal.min(3)) as usize,
        })
    };
    let (mut entries, mut strange) = (Vec::new(), Vec::new());
    for value in value["tracks"].as_array().into_iter().flatten() {
        match entry(value) {
            Some(entry) => entries.push(entry),
            None => strange.push(value.clone()),
        }
    }
    (entries, strange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use race_master_sim::car::Controls;
    use race_master_sim::track::Builder;

    #[test]
    fn tracks_are_kept_with_their_runs() {
        let mut shelf = Shelf::open(false);
        let track = Builder::new(6).with("start").with("finish").track;
        let print = track.fingerprint();
        let id = shelf.number();
        shelf.put(id, &shelf.name(" My  track\n"), &track).unwrap();
        let run = |time| Recording {
            track: print,
            controls: vec![Controls::new(0.0, 1.0, 0.0); time as usize],
            time,
            splits: Vec::new(),
        };
        assert_eq!(shelf.take(id, &run(900), 0), Ok(true));
        assert_eq!(shelf.take(id, &run(950), 0), Ok(false));
        // The medal is known only once the drivers are through.
        assert_eq!(shelf.take(id, &run(900), 2), Ok(true));
        assert_eq!(shelf.take(id, &run(900), 2), Ok(false));

        // On another state of the track it does not count, and comes back with the old one.
        let other = Builder::new(6).with("start").with("boost").track;
        shelf.put(id, "My track", &other).unwrap();
        assert!(shelf.get(id).unwrap().best(other.fingerprint()).is_none());
        shelf.put(id, "My track", &track).unwrap();
        assert_eq!(shelf.get(id).unwrap().best(print).unwrap().time, 900);

        shelf.double(id).unwrap();
        let names: Vec<_> = shelf.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["My track 2", "My track"]);

        let strange = json!({ "id": 9, "name": "Later", "text": "t2zzzzzzz" });
        let text = written(&shelf.entries, std::slice::from_ref(&strange));
        assert_eq!(read(&text), (shelf.entries.clone(), vec![strange]));
        shelf.remove(id).unwrap();
        assert!(shelf.get(id).is_none() && shelf.entries().len() == 1);
    }

    #[test]
    fn a_name_can_be_drawn() {
        assert_eq!(tidy("  Kurve\u{7}\u{1F600} No. 3 "), "Kurve No. 3");
        assert_eq!(tidy(&"x".repeat(99)).len(), LONGEST);
    }
}
