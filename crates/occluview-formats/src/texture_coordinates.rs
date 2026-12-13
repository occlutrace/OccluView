//! File UVs use a bottom-left origin; the renderer uses a top-left origin.
//! Readers and writers flip V at the boundary so external atlases stay upright.

/// Swap a V coordinate between file (bottom-left) and internal (top-left)
/// conventions. Readers and writers call this at the boundary; the result is
/// not clamped and non-finite input passes through.
pub(crate) fn flip_vertical(uv: [f32; 2]) -> [f32; 2] {
    [uv[0], 1.0 - uv[1]]
}
