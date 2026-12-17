use glam::DVec3;

use crate::EditVertex;

use super::interpolate_vertex;

#[test]
fn interpolate_vertex_clamps_t_and_zeroes_cancelled_normals() {
    let first = EditVertex {
        position: [0.0; 3],
        normal: [1.0, 0.0, 0.0],
        color: [10, 20, 30, 255],
        uv: [0.0, 1.0],
    };
    let second = EditVertex {
        position: [1.0; 3],
        normal: [-1.0, 0.0, 0.0],
        color: [11, 40, 60, 255],
        uv: [1.0, 0.0],
    };
    let position = DVec3::new(0.5, 0.5, 0.5);

    let blended = interpolate_vertex(first, second, 0.5, position);
    assert_eq!(blended.normal, [0.0; 3]);
    assert_eq!(blended.color, [11, 30, 45, 255]);
    assert_eq!(blended.uv, [0.5, 0.5]);
    assert_eq!(blended.position, [0.5; 3]);

    let clamped_low = interpolate_vertex(first, second, -1.0, position);
    assert_eq!(clamped_low.normal, first.normal);
    assert_eq!(clamped_low.color, first.color);
    assert_eq!(clamped_low.uv, first.uv);
    assert_eq!(clamped_low.position, [0.5; 3]);

    let clamped_high = interpolate_vertex(first, second, 2.0, position);
    assert_eq!(clamped_high.normal, second.normal);
    assert_eq!(clamped_high.color, second.color);
    assert_eq!(clamped_high.uv, second.uv);
    assert_eq!(clamped_high.position, [0.5; 3]);
}
