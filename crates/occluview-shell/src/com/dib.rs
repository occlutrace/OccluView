//! GDI 32-bit DIB section helpers for COM preview and thumbnail pixel buffers.

use std::mem::size_of;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
    HGDIOBJ,
};

use super::e_fail;

fn pixel_byte_len(width: u32, height: u32) -> Option<u32> {
    if width == 0 || height == 0 {
        return None;
    }
    width.checked_mul(height)?.checked_mul(4)
}

pub(super) fn pixels_to_hbitmap(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> windows::core::Result<HBITMAP> {
    let Some(byte_len) = pixel_byte_len(width, height) else {
        return Err(e_fail());
    };
    if pixels.len() != byte_len as usize {
        return Err(e_fail());
    }
    let mut bgra = vec![0u8; pixels.len()];
    {
        let (bgra_pixels, []) = bgra.as_chunks_mut::<4>() else {
            return Err(e_fail());
        };
        let (rgba_pixels, []) = pixels.as_chunks::<4>() else {
            return Err(e_fail());
        };
        for (dst, src) in bgra_pixels.iter_mut().zip(rgba_pixels) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
    }
    create_top_down_bgra_dib(width, height, &bgra)
}

pub(super) fn create_top_down_bgra_dib(
    width: u32,
    height: u32,
    bgra: &[u8],
) -> windows::core::Result<HBITMAP> {
    let Some(byte_len) = pixel_byte_len(width, height) else {
        return Err(e_fail());
    };
    if bgra.len() != byte_len as usize {
        return Err(e_fail());
    }
    let bitmap_info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative height = top-down DIB, matching the readback row order.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: byte_len,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: `bitmap_info` is a valid 32bpp BI_RGB descriptor; `bits` is an out-pointer GDI
    // writes.
    let hbmp = unsafe { CreateDIBSection(None, &bitmap_info, DIB_RGB_COLORS, &mut bits, None, 0) }?;
    if bits.is_null() {
        // Best-effort Win32 handle close before returning the allocation error.
        // SAFETY: `hbmp` was just allocated above and is not owned elsewhere.
        let _ = unsafe { DeleteObject(HGDIOBJ(hbmp.0)) };
        return Err(e_fail());
    }
    // SAFETY: CreateDIBSection allocated exactly `width*height*4` bytes and `bgra` is that long.
    unsafe { std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len()) };
    Ok(hbmp)
}

#[cfg(test)]
mod tests {
    use super::{create_top_down_bgra_dib, pixels_to_hbitmap};

    #[test]
    fn pixel_counts_that_overflow_are_rejected() {
        assert!(pixels_to_hbitmap(&[], u32::MAX, u32::MAX).is_err());
        assert!(create_top_down_bgra_dib(u32::MAX, u32::MAX, &[]).is_err());
    }

    #[test]
    fn pixel_buffer_that_does_not_match_the_dimensions_is_rejected() {
        assert!(pixels_to_hbitmap(&[0_u8; 15], 2, 2).is_err());
        assert!(create_top_down_bgra_dib(2, 2, &[0_u8; 15]).is_err());
    }

    #[test]
    fn zero_width_or_height_is_rejected() {
        assert!(pixels_to_hbitmap(&[], 0, 4).is_err());
        assert!(pixels_to_hbitmap(&[], 4, 0).is_err());
        assert!(create_top_down_bgra_dib(0, 4, &[]).is_err());
        assert!(create_top_down_bgra_dib(4, 0, &[]).is_err());
    }
}
