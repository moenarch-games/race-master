//! What the tyres stand on. A surface is a row of numbers: another one is another row.

/// The kind of road.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Surface {
    /// Grips hard and lets go late.
    #[default]
    Tarmac,
    /// Loose: about half the grip, and it goes on holding a car that slides.
    Dirt,
    /// Rolls as freely as anything and hardly turns or brakes: whatever is to be done on it has to be
    /// begun before it.
    Ice,
}

/// How a surface grips a tyre.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// Greatest force as a share of the load.
    pub mu: f32,
    /// Share of it that is left when the tyre slides freely.
    pub slide: f32,
    /// Slip ratio at the greatest force.
    pub peak_ratio: f32,
    /// Tangent of the slip angle at the greatest force.
    pub peak_angle: f32,
    /// Rolling resistance as a share of the load.
    pub rolling: f32,
}

impl Surface {
    pub const ALL: [Self; 3] = [Self::Tarmac, Self::Dirt, Self::Ice];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tarmac => "tarmac",
            Self::Dirt => "dirt",
            Self::Ice => "ice",
        }
    }

    #[must_use]
    pub const fn grip(self) -> Grip {
        match self {
            Self::Tarmac => Grip {
                mu: 1.6,
                slide: 0.86,
                peak_ratio: 0.12,
                peak_angle: 0.15,
                rolling: 0.010,
            },
            Self::Dirt => Grip {
                mu: 0.92,
                slide: 0.93,
                peak_ratio: 0.26,
                peak_angle: 0.32,
                rolling: 0.022,
            },
            Self::Ice => Grip {
                mu: 0.60,
                slide: 0.94,
                peak_ratio: 0.20,
                peak_angle: 0.24,
                rolling: 0.004,
            },
        }
    }
}
