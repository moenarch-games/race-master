//! The state hash and the seeded chance, on the owner's hash kernels.

use crate::math::Vector;
use hash_kernels::splitmix64;

/// Folds a state into 64 bits.
#[derive(Clone, Default)]
pub struct Hasher(u64);

impl Hasher {
    pub fn word(&mut self, value: u64) {
        self.0 = splitmix64(self.0 ^ value);
    }

    pub fn real(&mut self, value: f32) {
        self.word(u64::from(value.to_bits()));
    }

    pub fn vector(&mut self, value: Vector) {
        self.real(value.0);
        self.real(value.1);
        self.real(value.2);
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.word(u64::from_le_bytes(word));
        }
        self.word(bytes.len() as u64);
    }

    #[must_use]
    pub fn finish(&self) -> u64 {
        self.0
    }
}

/// A stream of chance fixed by a seed and a label: the simulation's only randomness.
#[derive(Clone, Debug)]
pub struct Chance {
    key: u64,
    drawn: u64,
}

impl Chance {
    #[must_use]
    pub fn new(seed: u64, label: u64) -> Self {
        Self {
            key: splitmix64(splitmix64(seed) ^ label),
            drawn: 0,
        }
    }

    pub fn word(&mut self) -> u64 {
        self.drawn += 1;
        splitmix64(self.key ^ self.drawn)
    }

    /// A value in `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        (self.word() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A value in `[low, high)`.
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    /// An index below `count`.
    pub fn below(&mut self, count: usize) -> usize {
        ((self.unit() * count as f32) as usize).min(count.saturating_sub(1))
    }

    /// Whether something with this probability happens.
    pub fn happens(&mut self, probability: f32) -> bool {
        self.unit() < probability
    }

    /// −1 or 1.
    pub fn side(&mut self) -> f32 {
        if self.happens(0.5) { 1.0 } else { -1.0 }
    }
}
