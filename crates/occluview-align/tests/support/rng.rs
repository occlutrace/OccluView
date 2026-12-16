//! Seeded `SplitMix64` state and noise specification for registration tests.

#![allow(
    unreachable_pub,
    reason = "integration test support modules are crate-local fixtures"
)]

/// Gaussian vertex displacement: standard deviation, seed, optional correlation length.
#[derive(Clone, Copy, Debug)]
pub struct NoiseSpec {
    /// Standard deviation in millimeters.
    pub sigma_mm: f64,
    /// Seed for the stream or lattice; the same spec and mesh reproduce the same field.
    pub seed: u64,
    /// Positive correlation length in millimeters; `None` draws each vertex independently.
    pub correlation_mm: Option<f64>,
}

/// `SplitMix64` stream state; `uniform` is bit-identical across platforms.
pub struct Rng(pub u64);

impl Rng {
    /// Uniform in `[0, 1)` with 53-bit resolution; advances the state.
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.
    }

    /// Standard normal sample; consumes two uniforms.
    pub fn gaussian(&mut self) -> f64 {
        (-2. * self.uniform().max(f64::MIN_POSITIVE).ln()).sqrt()
            * (std::f64::consts::TAU * self.uniform()).cos()
    }
}
