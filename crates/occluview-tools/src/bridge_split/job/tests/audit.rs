//! Audit proof: cached Bridge Split preparation must measure import rims in world millimeters.

use occluview_core::Vertex;

use super::*;

fn open_scaled_cube() -> Mesh {
    let positions = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    let vertices = positions
        .into_iter()
        .map(|position| {
            Vertex::at(Vec3::from_array(position) * 0.1).with_color([40, 120, 200, 255])
        })
        .collect();
    let mut indices = vec![
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3,
        1, 2, 6, 1, 6, 5,
    ];
    indices.drain(4 * 3..4 * 3 + 3);
    Mesh::new(None, vertices, indices).expect("the open cube fixture must be a valid mesh")
}
