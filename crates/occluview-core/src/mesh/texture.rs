/// A CPU-side decoded RGBA8 image attached to a mesh, sampled through the
/// UV channel of [`crate::Vertex`].
#[derive(Clone, Debug)]
pub struct MeshTexture {
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// `width * height * 4` RGBA8 pixels, row-major top-to-bottom.
    pub rgba: Vec<u8>,
}

impl MeshTexture {
    /// Construct from decoded RGBA8 pixels. Asserts the length matches
    /// `width * height * 4`.
    ///
    /// # Panics
    ///
    /// Panics when the RGBA byte count overflows `usize` or `rgba.len()` differs
    /// from `width * height * 4`. The renderer indexes the buffer by these
    /// dimensions, so a shorter buffer would read past its end.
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

    /// A 1x1 opaque white RGBA8 image. Used by tests and by callers that need
    /// a bound texture without image data.
    #[must_use]
    pub fn white_1x1() -> Self {
        Self {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        }
    }
}
