//! What the car throws up: dust and clods, powdered ice and its splinters, tyre smoke, spray and
//! sparks. Each is one of the engine's emitters, which spawns only what is asked of it, where a
//! wheel or the body touches something.

use crate::models::vec3;
use crate::shape::Dice;
use race_master_sim::car::{Wheel, build};
use race_master_sim::surface::Surface;
use render_engine::glam::{Mat4, UVec2, Vec2, Vec3};
use render_engine::material::Sampler;
use render_engine::particles::{
    ColorBlend, ColorOverLife, Emitter, Flipbook, Gradient, InitModifier, Orient, ParticleBlend,
    ParticleLighting, ParticleTexture, Spawner, TextureMapping, Value,
};
use render_engine::wgpu::{AddressMode, TextureFormat};
use render_engine::world::{EmitterId, TextureId, World};

/// Gravity as the car feels it (m/s²).
const FALLS: f32 = 16.0;
/// The picture of a cloud that turns over and thins out: so many frames a side.
const FRAMES: u32 = 4;

/// Colours (linear) of what lies on each road and beside it.
const DUST: Vec3 = Vec3::new(0.68, 0.48, 0.26);
const GRIT: Vec3 = Vec3::new(0.20, 0.11, 0.05);
const POWDER: Vec3 = Vec3::new(0.86, 0.93, 1.0);
const SMOKE: Vec3 = Vec3::new(0.62, 0.63, 0.66);
const SPRAY: Vec3 = Vec3::new(0.80, 0.92, 0.96);
const SPARK: Vec3 = Vec3::new(6.0, 2.6, 0.7);

/// What is thrown up of one matter: a cloud, and what flies out of it and falls.
#[derive(Clone, Copy)]
struct Matter {
    cloud: EmitterId,
    grains: Option<EmitterId>,
}

pub struct Effects {
    dust: Matter,
    powder: Matter,
    smoke: Matter,
    spray: Matter,
    sparks: EmitterId,
    dice: Dice,
    /// What each wheel has yet to throw up: of the cloud and of the grains.
    owed: [[f32; 2]; 4],
}

fn most(value: f32, from: f32, to: f32) -> f32 {
    ((value - from) / (to - from)).clamp(0.0, 1.0)
}

/// Between two places or velocities of an emitter's space, which [`thrown`] makes: x is across what
/// is touched, y away from it, and z a share of the car's own velocity.
fn between(min: [f32; 3], max: [f32; 3]) -> Value<Vec3> {
    Value::Uniform {
        min: Vec3::from(min),
        max: Vec3::from(max),
    }
}

/// The space of what is thrown up at `at` off something that faces along `normal`.
fn thrown(at: Vec3, normal: Vec3, velocity: Vec3) -> Mat4 {
    let across = velocity
        .cross(normal)
        .try_normalize()
        .unwrap_or_else(|| normal.any_orthonormal_vector());
    Mat4::from_cols(
        across.extend(0.0),
        normal.extend(0.0),
        velocity.extend(0.0),
        at.extend(1.0),
    )
}

/// How far back along the way something may begin: what the car covers in a tick (seconds).
const BEHIND: f32 = -0.012;

/// The look and life of a cloud.
struct Cloud {
    color: Vec3,
    solid: f32,
    seconds: (f32, f32),
    /// How large it is at first and at last (metres).
    size: (f32, f32),
    velocity: Value<Vec3>,
    /// How far about the place it begins (metres).
    about: f32,
}

/// Emitters that only spawn what a burst asks for.
fn waiting(seed: u32, init: Vec<InitModifier>) -> Emitter {
    Emitter {
        capacity: 512,
        spawner: Spawner::once(0.0),
        seed,
        init,
        accel: Vec3::ZERO,
        size_over_life: None,
        color_over_life: None,
        orient: Orient::CameraPlane,
        texture: None,
        roundness: 0.0,
        depth_fade: 0.0,
        lighting: Some(ParticleLighting::diffuse()),
        fog: false,
        blend: ParticleBlend::Alpha,
        active: false,
        cosmetic: true,
    }
}

/// Over a life: at each age this share of the colour's brightness and how solid it is.
fn colored<const N: usize>(color: Vec3, keys: [(f32, f32, f32); N]) -> Option<ColorOverLife> {
    let keys = keys.map(|(age, bright, solid)| (age, (color * bright).extend(solid)));
    Some(ColorOverLife {
        gradient: Gradient::new(keys.to_vec()),
        blend: ColorBlend::Overwrite,
    })
}

fn lasting((min, max): (f32, f32)) -> InitModifier {
    InitModifier::Lifetime(Value::Uniform { min, max })
}

fn cloud(world: &mut World, picture: TextureId, seed: u32, of: &Cloud) -> EmitterId {
    let (from, to) = of.size;
    // It opens fast and then slowly, comes at once and goes slowly.
    let size = [(0.0, 0.0), (0.25, 0.48), (0.6, 0.8), (1.0, 1.0)];
    let size = size.map(|(age, share)| (age, Vec2::splat(from + (to - from) * share)));
    let place = between([-of.about, 0.0, BEHIND], [of.about, of.about, 0.0]);
    world.add_emitter(&Emitter {
        accel: Vec3::Y * 0.3,
        size_over_life: Some(Gradient::new(size.to_vec())),
        color_over_life: colored(
            of.color,
            [
                (0.0, 1.0, 0.0),
                (0.06, 1.0, of.solid),
                (0.4, 1.0, of.solid * 0.55),
                (1.0, 1.0, 0.0),
            ],
        ),
        texture: Some(ParticleTexture {
            texture: picture,
            mapping: TextureMapping::ModulateOpacityFromR,
            flipbook: Some(Flipbook {
                grid: UVec2::splat(FRAMES),
                frames: FRAMES * FRAMES,
            }),
        }),
        depth_fade: 0.4,
        ..waiting(
            seed,
            vec![
                InitModifier::Position(place),
                InitModifier::Velocity(of.velocity),
                lasting(of.seconds),
            ],
        )
    })
}

/// Clods, splinters or drops of about this size, that fly and fall.
fn grains(world: &mut World, seed: u32, color: Vec3, size: f32, flies: Value<Vec3>) -> EmitterId {
    world.add_emitter(&Emitter {
        accel: Vec3::NEG_Y * FALLS,
        color_over_life: colored(color, [(0.0, 1.0, 1.0), (0.7, 1.0, 1.0), (1.0, 1.0, 0.0)]),
        roundness: 1.0,
        ..waiting(
            seed,
            vec![
                InitModifier::Position(between([-0.12, 0.0, BEHIND], [0.12, 0.1, 0.0])),
                InitModifier::Velocity(flies),
                lasting((0.3, 0.7)),
                InitModifier::Size(Value::Uniform {
                    min: size * 0.5,
                    max: size * 1.5,
                }),
            ],
        )
    })
}

fn sparks(world: &mut World) -> EmitterId {
    // The first number is a streak's length.
    let size = [(0.0, Vec2::new(0.70, 0.055)), (1.0, Vec2::new(0.20, 0.020))];
    world.add_emitter(&Emitter {
        accel: Vec3::NEG_Y * 12.0,
        size_over_life: Some(Gradient::new(size.to_vec())),
        color_over_life: colored(SPARK, [(0.0, 1.0, 1.0), (0.5, 0.6, 1.0), (1.0, 0.2, 0.0)]),
        orient: Orient::AlongVelocity,
        roundness: 0.7,
        lighting: None,
        ..waiting(
            31,
            vec![
                InitModifier::Position(between([-0.1, 0.0, BEHIND], [0.1, 0.1, 0.0])),
                InitModifier::Velocity(between([-2.2, 0.5, 0.35], [2.2, 5.5, 0.95])),
                lasting((0.2, 0.7)),
            ],
        )
    })
}

impl Effects {
    pub fn new(world: &mut World) -> Self {
        let picture = include_bytes!("../assets/surfaces/cloud.jpg");
        let mut picture = crate::kit::picture(picture, TextureFormat::Rgba8Unorm, 1);
        // Smaller ones would mix a frame with the next.
        picture.levels.truncate(5);
        picture.sampler = Sampler {
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..Sampler::default()
        };
        let picture = world.add_texture(&picture);
        let mut of = |seed, color, solid, seconds, size| {
            let of = Cloud {
                color,
                solid,
                seconds,
                size,
                velocity: between([-0.9, 0.5, 0.12], [0.9, 1.9, 0.30]),
                about: 0.12,
            };
            cloud(world, picture, seed, &of)
        };
        let dust = of(11, DUST, 0.55, (0.7, 1.5), (0.7, 4.4));
        let powder = of(12, POWDER, 0.58, (0.45, 0.95), (0.6, 3.0));
        let smoke = of(13, SMOKE, 0.62, (0.8, 1.7), (0.7, 4.6));
        let splash = Cloud {
            color: SPRAY,
            solid: 0.7,
            seconds: (0.5, 1.0),
            size: (0.8, 3.4),
            velocity: between([-5.0, 1.0, 0.05], [5.0, 7.0, 0.25]),
            about: 1.2,
        };
        let spray = cloud(world, picture, 14, &splash);
        let flies = between([-1.4, 1.2, 0.30], [1.4, 4.5, 0.70]);
        let leaps = between([-6.0, 4.0, 0.05], [6.0, 13.0, 0.30]);
        let clods = grains(world, 21, GRIT, 0.036, flies);
        let splinters = grains(world, 22, POWDER, 0.030, flies);
        let drops = grains(world, 23, SPRAY, 0.11, leaps);
        let matter = |cloud, grains| Matter { cloud, grains };
        Self {
            dust: matter(dust, Some(clods)),
            powder: matter(powder, Some(splinters)),
            smoke: matter(smoke, None),
            spray: matter(spray, Some(drops)),
            sparks: sparks(world),
            dice: Dice::new(5),
            owed: [[0.0; 2]; 4],
        }
    }

    /// Nothing is owed any more; what flies goes by itself.
    pub fn clear(&mut self) {
        self.owed = [[0.0; 2]; 4];
    }

    const fn on(&self, surface: Surface) -> Matter {
        match surface {
            Surface::Dirt => self.dust,
            Surface::Ice => self.powder,
            Surface::Tarmac => self.smoke,
        }
    }

    /// What the wheels throw up in a tick of so many seconds, at the car's `velocity`.
    pub fn roll(&mut self, world: &mut World, wheels: &[Wheel; 4], velocity: Vec3, seconds: f32) {
        let speed = velocity.length();
        for (i, wheel) in wheels.iter().enumerate().filter(|(_, w)| w.grounded()) {
            let slides = most(wheel.slip, 0.9, 1.5) * most(wheel.scrub, 3.0, 10.0);
            // Of the cloud and of the grains, a second.
            let rates = match wheel.surface {
                Surface::Dirt => {
                    let stirs = most(speed, 5.0, 45.0).max(most(wheel.scrub, 1.0, 8.0));
                    [120.0 * stirs, 45.0 * stirs]
                }
                Surface::Ice => {
                    let cuts = most(wheel.scrub, 0.6, 5.0).max(0.3 * most(speed, 15.0, 50.0));
                    [90.0 * cuts, 50.0 * cuts]
                }
                Surface::Tarmac => [110.0 * slides, 0.0],
            };
            // The rear wheels do most of it.
            let share = if i < 2 { 0.35 } else { 1.0 };
            let of = self.on(wheel.surface);
            let normal = vec3(wheel.normal);
            let space = thrown(vec3(wheel.contact) + normal * 0.18, normal, velocity);
            for (k, emitter) in [Some(of.cloud), of.grains].into_iter().enumerate() {
                self.owed[i][k] += rates[k] * share * seconds;
                let whole = self.owed[i][k].floor();
                self.owed[i][k] -= whole;
                if let Some(emitter) = emitter {
                    world.burst(emitter, whole as u32, space);
                }
            }
        }
    }

    /// The car comes down on its wheels, `hard` of the hardest.
    pub fn land(&mut self, world: &mut World, wheels: &[Wheel; 4], velocity: Vec3, hard: f32) {
        for wheel in wheels.iter().filter(|wheel| wheel.grounded()) {
            let of = self.on(wheel.surface);
            let (at, normal) = (vec3(wheel.contact), vec3(wheel.normal));
            let across = velocity.cross(normal).normalize_or(Vec3::X);
            for _ in 0..3 {
                let aside = across * self.dice.between(-0.7, 0.7);
                let space = thrown(at + normal * 0.2 + aside, normal, velocity);
                world.burst(of.cloud, (1.0 + 5.0 * hard) as u32, space);
                if let Some(grains) = of.grains {
                    world.burst(grains, (8.0 * hard) as u32, space);
                }
            }
        }
    }

    /// The body scrapes along something at `at` that faces along `normal`.
    pub fn sparks(&self, world: &mut World, at: Vec3, normal: Vec3, velocity: Vec3, count: u32) {
        world.burst(self.sparks, count, thrown(at, normal, velocity));
    }

    /// The car goes into the sea or the snow, or, where it is dry, into sand.
    pub fn plunge(&self, world: &mut World, at: Vec3, velocity: Vec3, dry: bool) {
        let of = if dry { self.dust } else { self.spray };
        let space = thrown(at.with_y(0.1), Vec3::Y, velocity.with_y(0.0));
        world.burst(of.cloud, 40, space);
        if let Some(grains) = of.grains {
            world.burst(grains, 90, space);
        }
    }
}

/// The corner of the body, in the car's own space, that scrapes along a rail on this side: 1 right,
/// −1 left; at its nose if it points toward the rail, else at its tail.
pub fn corner(side: f32, nose: bool) -> Vec3 {
    let (middle, half, _) = build::BLOCKS[0];
    let along = if nose { -half.2 } else { half.2 };
    vec3(middle) + Vec3::new(side * half.0, 0.0, along)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_thrown_up_goes_the_cars_way_and_off_the_road() {
        let ahead = Vec3::new(3.0, 0.0, -40.0);
        let space = thrown(Vec3::new(1.0, 2.0, 3.0), Vec3::Y, ahead);
        assert_eq!(space.transform_point3(Vec3::ZERO), Vec3::new(1.0, 2.0, 3.0));
        let flies = space.transform_vector3(Vec3::new(0.0, 2.0, 0.5));
        assert!(flies.distance(ahead * 0.5 + Vec3::Y * 2.0) < 1e-4);
        // A car that stands throws nothing out of the world.
        let still = thrown(Vec3::ZERO, Vec3::Y, Vec3::ZERO);
        assert!(still.is_finite() && (still.x_axis.length() - 1.0).abs() < 1e-5);
        assert!(corner(1.0, true).z < 0.0 && corner(-1.0, false).x < 0.0);
    }
}
