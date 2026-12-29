//! The land a track lies in. It is only looked at: it changes nothing about how a track is driven,
//! and times do not belong to it. Whoever builds a track chooses; a track that says nothing lies
//! where its road belongs.

use crate::surface::Surface;
use crate::track::{Placed, Track};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Biome {
    /// Tarmac over shallow water.
    #[default]
    Sea,
    /// Dirt between red rocks.
    Canyon,
    /// Ice under snowy mountains.
    Snow,
}

/// All of them. Texts name a biome by its number here: new ones go to the end.
pub const BIOMES: [Biome; 3] = [Biome::Sea, Biome::Canyon, Biome::Snow];

/// The shares of a road's length from which ice and dirt decide where it lies. Ice comes in short
/// stretches: a little of it is a lot.
const ICY: f32 = 0.05;
const DUSTY: f32 = 0.15;

impl Biome {
    #[must_use]
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// What its files are called.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Sea => "sea",
            Self::Canyon => "canyon",
            Self::Snow => "snow",
        }
    }

    /// What it is called.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sea => "Shallow sea",
            Self::Canyon => "Red canyon",
            Self::Snow => "Frozen fjord",
        }
    }

    #[must_use]
    pub fn named(id: &str) -> Option<Self> {
        BIOMES.into_iter().find(|biome| biome.id() == id)
    }

    /// Where a road belongs: with some ice in the snow, with some dirt in the canyon, else at sea. It
    /// depends on nothing but the road, so a track that says nothing lies in the same land for ever.
    #[must_use]
    pub fn of(parts: &[Placed]) -> Self {
        let long = |of: Surface| -> f32 {
            let parts = parts.iter().filter(|part| part.surface == of);
            parts.map(|part| part.piece().length).sum()
        };
        let [tarmac, dirt, ice] = Surface::ALL.map(long);
        let all = tarmac + dirt + ice;
        if ice > ICY * all {
            Self::Snow
        } else if dirt > DUSTY * all {
            Self::Canyon
        } else {
            Self::Sea
        }
    }
}

impl Track {
    /// Where it lies.
    #[must_use]
    pub fn lies(&self) -> Biome {
        self.biome.unwrap_or_else(|| Biome::of(&self.parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_and_a_name_lead_back_to_their_biome() {
        for (i, biome) in BIOMES.into_iter().enumerate() {
            assert_eq!(usize::from(biome.number()), i);
            assert_eq!(Biome::named(biome.id()), Some(biome));
        }
    }
}
