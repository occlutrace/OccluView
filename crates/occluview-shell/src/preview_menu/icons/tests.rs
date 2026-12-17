use super::*;

const ALL_ICONS: [PreviewMenuIcon; 3] = [
    PreviewMenuIcon::Open,
    PreviewMenuIcon::FitView,
    PreviewMenuIcon::Wireframe,
];

fn alpha_at(pixels: &[u8], size: usize, x: usize, y: usize) -> u8 {
    pixels[(y * size + x) * 4 + 3]
}

#[test]
fn every_icon_rasterizes_to_the_requested_size() {
    for size in [16u32, 20, 32] {
        for icon in ALL_ICONS {
            let pixels = icon.rasterize(size);
            assert_eq!(
                pixels.len(),
                (size * size * 4) as usize,
                "icon {icon:?} at {size}px should fill the buffer"
            );
        }
    }
}

#[test]
fn a_zero_size_icon_rasterizes_a_single_pixel() {
    for icon in ALL_ICONS {
        let pixels = icon.rasterize(0);
        assert_eq!(
            pixels.len(),
            4,
            "icon {icon:?} at 0px should clamp to one pixel"
        );
    }
}

#[test]
fn icons_draw_something_but_leave_transparent_padding() {
    let size = 16usize;
    for icon in ALL_ICONS {
        let pixels = icon.rasterize(size as u32);
        let total_alpha: u32 = pixels
            .iter()
            .skip(3)
            .step_by(4)
            .map(|&a| u32::from(a))
            .sum();
        assert!(
            total_alpha > 0,
            "icon {icon:?} should draw at least one pixel"
        );
        for (x, y) in [(0, 0), (size - 1, 0), (0, size - 1), (size - 1, size - 1)] {
            assert_eq!(
                alpha_at(&pixels, size, x, y),
                0,
                "icon {icon:?} should keep corner ({x},{y}) transparent"
            );
        }
    }
}

#[test]
fn drawn_pixels_are_white_with_coverage_in_alpha() {
    for icon in ALL_ICONS {
        let pixels = icon.rasterize(16);
        for chunk in pixels.as_chunks::<4>().0 {
            if chunk[3] > 0 {
                assert_eq!(
                    [chunk[0], chunk[1], chunk[2]],
                    [255, 255, 255],
                    "icon {icon:?} must emit a white straight-alpha mask"
                );
            }
        }
    }
}
