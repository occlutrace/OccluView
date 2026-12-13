//! Shape-preserving influence band outside a brush selection.

/// Falloff rings in the shape-preserve skirt outside a brush selection.
pub const DEFAULT_PRESERVE_RINGS: usize = 3;

/// Preserved share `rings_out` rings outside the selection: 0 at the rim, 1 at `falloff_rings`.
pub fn preserve_alpha(rings_out: u32, falloff_rings: usize) -> f64 {
    if rings_out == 0 {
        return 0.0;
    }
    if falloff_rings == 0 {
        return 1.0;
    }
    let t = (rings_out as f64 / falloff_rings as f64).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
