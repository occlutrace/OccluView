//! Deterministic random state and noise specification for the registration
//! test binaries.

/// Gaussian normal displacement: `sigma_mm` standard deviation, `seed`, and an
/// optional correlation length in millimetres.
#[derive(Clone, Copy, Debug)]
pub struct NoiseSpec {
    pub sigma_mm: f64,
    pub seed: u64,
    pub correlation_mm: Option<f64>,
}
/// SplitMix64 mixer; deterministic across platforms.
pub struct Rng(pub u64);
impl Rng {
    /// Uniform value in `[0, 1)`.
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.
    }
    /// Standard normal sample from the Box-Muller transform.
    pub fn gaussian(&mut self) -> f64 {
        (-2. * self.uniform().max(f64::MIN_POSITIVE).ln()).sqrt()
            * (std::f64::consts::TAU * self.uniform()).cos()
    }
}
