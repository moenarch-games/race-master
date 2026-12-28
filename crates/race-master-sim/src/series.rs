//! The tracks that come with the game, from the easiest to the hardest. They are plain track texts,
//! as anybody could send one: `examples/tracks.rs series` wrote them from seeds, and a track made
//! by hand can stand in the same place. They are driven in [`TOURS`].

use crate::pilot::Plan;
use crate::track::{Course, Track};
use serde::Deserialize;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub name: String,
    /// What the track is about, in a few words.
    pub note: String,
    /// The track, see [`Track::to_text`].
    pub text: String,
    /// Bronze, silver, gold and the pilot's in ticks, as the drivers make them; the tests drive them
    /// again.
    pub times: [u32; 4],
    /// What the pilot knows of it, see [`Plan::to_text`].
    pub pilot: String,
}

impl Entry {
    /// # Panics
    ///
    /// If the file holds a damaged track, which the tests rule out.
    #[must_use]
    pub fn track(&self) -> Track {
        Track::from_text(&self.text).expect("a track of the series")
    }

    /// # Panics
    ///
    /// If the plan is for another track than this one's `course`, which the tests rule out.
    #[must_use]
    pub fn plan(&self, course: &Course) -> Plan {
        Plan::from_text(&self.pilot, course).expect("the pilot's plan for this track")
    }
}

/// Tracks of the series that belong together, one after the other. Their times add up to one more
/// time to beat.
#[derive(Clone, Debug)]
pub struct Tour {
    pub name: &'static str,
    /// Places in [`SERIES`].
    pub tracks: Range<usize>,
}

pub const TOURS: [Tour; 3] = [
    Tour {
        name: "Shallows",
        tracks: 0..3,
    },
    Tour {
        name: "Breakwaters",
        tracks: 3..6,
    },
    Tour {
        name: "Open Sea",
        tracks: 6..10,
    },
];

impl Tour {
    /// The tour a track of the series is in.
    #[must_use]
    pub fn of(track: usize) -> Option<usize> {
        TOURS.iter().position(|tour| tour.tracks.contains(&track))
    }

    /// Bronze, silver, gold and the pilot's for all of its tracks together.
    #[must_use]
    pub fn times(&self) -> [u32; 4] {
        let of = |medal: usize| {
            let tracks = SERIES[self.tracks.clone()].iter();
            tracks.map(|entry| entry.times[medal]).sum()
        };
        [0, 1, 2, 3].map(of)
    }
}

pub static SERIES: LazyLock<Vec<Entry>> =
    LazyLock::new(|| serde_json::from_str(include_str!("series.json")).expect("the series' file"));
