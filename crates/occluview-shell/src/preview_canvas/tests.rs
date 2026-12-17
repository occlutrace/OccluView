use super::center_square_on_canvas;

const LIGHT: [u8; 4] = [204, 209, 214, 255];

#[test]
fn a_transparent_square_leaves_the_canvas_as_it_was() {
    let square = vec![0u8; 2 * 2 * 4];
    let canvas = center_square_on_canvas(&square, 2, 4, 4, LIGHT);
    for pixel in canvas.as_chunks::<4>().0 {
        assert_eq!(*pixel, LIGHT, "a fully transparent square painted nothing");
    }
}

#[test]
fn an_opaque_pixel_lands_exactly_where_it_was_drawn() {
    let mut square = vec![0u8; 2 * 2 * 4];
    square[0..4].copy_from_slice(&[10, 20, 30, 255]);
    let canvas = center_square_on_canvas(&square, 2, 4, 4, LIGHT);
    let top_left = (4 + 1) * 4;
    assert_eq!(&canvas[top_left..top_left + 4], &[10, 20, 30, 255]);
}

#[test]
fn a_half_covered_pixel_meets_the_canvas_halfway() {
    let mut square = vec![0u8; 4];
    square.copy_from_slice(&[0, 0, 0, 128]);
    let canvas = center_square_on_canvas(&square, 1, 1, 1, LIGHT);
    assert_eq!(canvas[0], 102, "expected the two to mix, got {}", canvas[0]);
    assert_eq!(canvas[3], 255, "the pane's canvas stays opaque");
}

#[test]
fn a_short_square_buffer_draws_only_the_background() {
    let canvas = center_square_on_canvas(&[], 1, 2, 2, LIGHT);
    for pixel in canvas.as_chunks::<4>().0 {
        assert_eq!(*pixel, LIGHT);
    }
}
