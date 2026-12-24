//! The tracks that come with the game, from the easiest to the hardest. They are plain track texts,
//! as anybody could send one: `examples/tracks.rs series` wrote them from seeds, and a track made
//! by hand can stand in the same place.

use crate::track::Track;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub name: String,
    /// What the track is about, in a few words.
    pub note: String,
    /// The track, see [`Track::to_text`].
    pub text: String,
}

impl Entry {
    /// # Panics
    ///
    /// If the file holds a damaged track, which the tests rule out.
    #[must_use]
    pub fn track(&self) -> Track {
        Track::from_text(&self.text).expect("a track of the series")
    }
}

pub static SERIES: LazyLock<Vec<Entry>> =
    LazyLock::new(|| serde_json::from_str(include_str!("series.json")).expect("the series' file"));
