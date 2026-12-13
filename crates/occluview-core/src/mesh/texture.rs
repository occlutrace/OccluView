/// RGBA8 pixels for a mesh material.
#[derive(Clone, Debug)]
pub struct MeshTexture {
    /// Texture width in texels.
    pub width: u32,
    /// Texture height in texels.
    pub height: u32,
    /// `width * height * 4` bytes, row-major RGBA8.
    pub rgba: Vec<u8>,
}

impl MeshTexture {
    /// Construct from RGBA8 pixels; panics unless `rgba.len()` is `width * height * 4`.
    ///
    /// # Panics
    ///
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

    /// One white texel, for meshes that need a complete material without an image.
    #[must_use]
    pub fn white_1x1() -> Self {
        Self {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        }
    }
}
