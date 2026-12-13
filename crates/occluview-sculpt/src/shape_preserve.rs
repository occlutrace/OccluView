//! Shape-preserving influence band outside a brush selection.
//!
//! Callers multiply their motion by 1.0 - preserve_alpha(...): 0 at the
//! selection rim means full motion, 1 means the original shape is held. This
//! module only measures ring distance and shapes the ramp.

/// Blend width in rings used by the sculpt session: 3. One ring leaves the
/// crease the ramp exists to remove; a much wider band reaches past the dab's
/// mechanical influence.
pub const DEFAULT_PRESERVE_RINGS: usize = 3;

/// Preserved share of the original shape `rings_out` rings outside the
/// selection edge: 0 at the rim (moves with the brush), 1 at `falloff_rings`
/// out and beyond (fully held). Ring 0 names the selected vertices
/// themselves, which always move fully. A zero falloff means no band: outside
/// is held immediately. Integer inputs admit no NaN, so the answer is finite
/// by construction.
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
