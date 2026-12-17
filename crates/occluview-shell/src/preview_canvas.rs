//! Composites a centered RGBA square over a filled canvas with source-over blending.
//! Canvas and square sizes are clamped, and a short square buffer draws background only.

/// Draw an RGBA `square` centered on a `width` x `height` canvas over `background`; a short
/// buffer draws background only.
#[must_use]
pub(crate) fn center_square_on_canvas(
    square: &[u8],
    side_px: u16,
    width: u32,
    height: u32,
    background: [u8; 4],
) -> Vec<u8> {
    let width = width.max(1) as usize;
    let height = height.max(1) as usize;
    let side = usize::from(side_px).min(width).min(height).max(1);
    let mut canvas = vec![0u8; width * height * 4];
    for pixel in canvas.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&background);
    }
    if square.len() < side * side * 4 {
        return canvas;
    }
    let x0 = (width - side) / 2;
    let y0 = (height - side) / 2;
    for y in 0..side {
        for x in 0..side {
            let src = (y * side + x) * 4;
            let dst = ((y0 + y) * width + x0 + x) * 4;
            let alpha = u32::from(square[src + 3]);
            if alpha == 0 {
                continue;
            }
            if alpha == 255 {
                canvas[dst..dst + 4].copy_from_slice(&square[src..src + 4]);
                continue;
            }
            for channel in 0..3 {
                let over = u32::from(square[src + channel]) * alpha;
                let under = u32::from(canvas[dst + channel]) * (255 - alpha);
                canvas[dst + channel] = u8::try_from((over + under + 127) / 255).unwrap_or(255);
            }
            canvas[dst + 3] = 255;
        }
    }
    canvas
}

#[cfg(test)]
mod tests;
