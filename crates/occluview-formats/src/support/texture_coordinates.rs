//! File UVs use a bottom-left origin; internal UVs use top-left.

/// Swap V between file and internal conventions. Not clamped; non-finite passes through.
pub(crate) fn flip_vertical(uv: [f32; 2]) -> [f32; 2] {
    [uv[0], 1.0 - uv[1]]
}
