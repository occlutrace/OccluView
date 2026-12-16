//! RGBA8 texture storage whose dimensions and pixel buffer are validated on construction.

/// RGBA8 pixels for a mesh material. `rgba` must hold `width * height * 4` bytes;
/// [`MeshTexture::new`] enforces this, while struct literals can break it.
#[derive(Clone, Debug)]
pub struct MeshTexture {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// `width * height * 4` bytes, row-major RGBA8.
    pub rgba: Vec<u8>,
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
            rgba,
        }
    }

    /// One white texel.
    #[must_use]
    pub fn white_1x1() -> Self {
        Self {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        }
    }
}

#[cfg(test)]
mod tests;
