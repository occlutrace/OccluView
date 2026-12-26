//! RGBA8 texture storage whose dimensions and pixel buffer are validated on construction.

use std::sync::Arc;

/// RGBA8 pixels for a mesh material. Built only by [`MeshTexture::new`] and
/// [`MeshTexture::white_1x1`], so the buffer always holds `width * height * 4` bytes.
///
/// ```compile_fail,E0451
/// use std::sync::Arc;
///
/// use occluview_core::MeshTexture;
///
/// let texture = MeshTexture {
///     width: 2,
///     height: 1,
///     rgba: Arc::new(vec![0_u8; 8]),
/// };
/// assert_eq!(texture.width(), 2);
/// ```
#[derive(Clone, Debug)]
pub struct MeshTexture {
    width: u32,
    height: u32,
    rgba: Arc<Vec<u8>>,
}

impl MeshTexture {
    /// Construct from RGBA8 pixels.
    ///
    /// # Panics
    /// Panics when the dimensions overflow `usize` or `rgba` has the wrong length.
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        assert_eq!(
            expected_len,
            Some(rgba.len()),
            "texture dimensions overflow RGBA8 byte length or buffer length does not match"
        );
        Self {
            width,
            height,
            rgba: Arc::new(rgba),
        }
    }

    /// One white texel.
    #[must_use]
    pub fn white_1x1() -> Self {
        Self {
            width: 1,
            height: 1,
            rgba: Arc::new(vec![255, 255, 255, 255]),
        }
    }

    /// Width in texels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Row-major RGBA8 pixels, `width * height * 4` bytes.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Bytes reserved for the pixel buffer, including spare capacity.
    pub(super) fn allocation_bytes(&self) -> usize {
        self.rgba.capacity()
    }
}

#[cfg(test)]
mod tests;
