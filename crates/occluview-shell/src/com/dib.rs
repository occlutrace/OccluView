use super::e_fail;
use std::mem::size_of;
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
    HGDIOBJ,
};

/// Build a 32bpp top-down BGRA HBITMAP from top-down RGBA8 pixels.
/// Rows stay top-down; the caller owns the returned handle.
pub(super) fn pixels_to_hbitmap(pixels: &[u8], width: u32, height: u32) -> windows::core::Result<HBITMAP> {
    if width == 0 || height == 0 || pixels.len() != (width * height * 4) as usize {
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
            dst[0] = src[2]; // B
            dst[1] = src[1]; // G
            dst[2] = src[0]; // R
            dst[3] = src[3]; // A
        }
    }
    create_top_down_bgra_dib(width, height, &bgra)
}

/// Allocate a 32bpp top-down BGRA DIB and copy `bgra` into it.
///
/// The one `CreateDIBSection` site in this crate, so the null-bits guard here
/// covers every caller: thumbnail pixels and context-menu glyphs. The caller
/// owns the returned handle.
pub(super) fn create_top_down_bgra_dib(
    width: u32,
    height: u32,
    bgra: &[u8],
) -> windows::core::Result<HBITMAP> {
    if width == 0 || height == 0 || bgra.len() != (width * height * 4) as usize {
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
            biSizeImage: width * height * 4,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: `bitmap_info` is a valid 32bpp BI_RGB DIB descriptor, `bits`
    // is an out-pointer written by GDI, and the returned handle is owned by
    // the caller.
    let hbmp = unsafe { CreateDIBSection(None, &bitmap_info, DIB_RGB_COLORS, &mut bits, None, 0) }?;
    if bits.is_null() {
        // A handle with null bits would leak a GDI object on this error path.
        // SAFETY: `hbmp` was just allocated above and is not owned elsewhere.
        let _ = unsafe { DeleteObject(HGDIOBJ(hbmp.0)) };
        return Err(e_fail());
    }
    // SAFETY: CreateDIBSection allocated at least width*height*4 bytes for
    // this 32bpp DIB, and `bgra` has exactly that many initialized bytes.
    unsafe { std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len()) };
    Ok(hbmp)
}
