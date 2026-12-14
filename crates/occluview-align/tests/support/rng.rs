//! Deterministic random state and noise specification for registration tests.

/// Gaussian displacement parameters for synthetic registration noise.
#[derive(Clone, Copy, Debug)]
pub struct NoiseSpec {
    /// Standard deviation of the displacement, in millimeters.
    pub sigma_mm: f64,
    /// Stream seed. The same seed and mesh reproduce the same field.
    pub seed: u64,
    /// Correlation length in millimeters; must be finite and positive. `None`
    /// draws each vertex independently.
    pub correlation_mm: Option<f64>,
}

/// SplitMix64 stream state. Construct with any seed. `uniform` is
/// bit-identical across platforms; `gaussian` also rounds through the platform
/// `ln`, `sqrt` and `cos`.
pub struct Rng(pub u64);

impl Rng {
    /// Uniform in `[0, 1)` with 53-bit resolution. Advances the state.
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.
    }

    /// Standard normal sample. Consumes two uniforms.
    pub fn gaussian(&mut self) -> f64 {
        (-2. * self.uniform().max(f64::MIN_POSITIVE).ln()).sqrt()
            * (std::f64::consts::TAU * self.uniform()).cos()
    }
}
