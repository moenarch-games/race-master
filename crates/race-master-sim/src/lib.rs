//! The simulation. It draws nothing, reads no input and knows no clock.

pub mod account;
pub mod biome;
pub mod car;
pub mod driver;
pub mod edit;
pub mod generate;
pub mod ground;
pub mod hash;
pub mod math;
pub mod medals;
pub mod piece;
pub mod pilot;
pub mod proving;
pub mod replay;
pub mod run;
pub mod series;
pub mod surface;
pub mod track;
pub mod tyre;

use physics_engine::approximate::{Config, World};

/// A run goes by ticks of a hundredth of a second, which are also what the clock shows.
pub const TICK: f32 = 1.0 / TICKS as f32;
pub const TICKS: u32 = 100;
/// Physics steps in a tick, and their length: a car at 360 km/h moves half a metre in one.
pub const STEPS: u32 = 2;
pub const STEP: f32 = TICK / STEPS as f32;

/// More than on Earth: a car this fast would float over every crest, and come down after the next
/// bend (m/s²).
pub const GRAVITY: f32 = 16.0;

/// An empty world as every run and every test uses it.
///
/// # Panics
///
/// If physics-engine refuses the settings below.
#[must_use]
pub fn physics() -> World {
    World::new(Config {
        // The tyres' forces are fixed for a whole step, so the engine's own substeps gain nothing.
        substeps: 1,
        gravity: math::Vector(0.0, -GRAVITY, 0.0),
        report_contact_impulses: true,
        ..Config::default()
    })
    .expect("valid settings")
}
