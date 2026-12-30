use super::*;

#[test]
fn prepare_accepts_a_whole_triangle_mesh() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(BrushSession::prepare(&buffers).is_ok());
}

#[test]
fn prepare_rejects_a_point_cloud() {
    let buffers = MeshEditBuffers {
        vertices: vec![EditVertex::at([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::PointCloud,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_a_triangle_mesh_without_triangles() {
    let buffers = MeshEditBuffers {
        vertices: vec![EditVertex::at([0.0, 0.0, 0.0])],
        indices: Vec::new(),
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_an_index_count_that_is_not_whole_triangles() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_an_index_past_the_last_vertex() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 3],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

#[test]
fn prepare_rejects_a_non_finite_vertex_position() {
    let buffers = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([f32::NAN, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(matches!(
        BrushSession::prepare(&buffers),
        Err(MeshEditError::MalformedMesh { .. })
    ));
}

/// Flat 8 x 8 mm sheet of 1 mm cells cut into two texture charts along `x = 0`: `u` stays in
/// `0..=0.4` on the left and in `0.6..=1` on the right, and each chart has its own color.
fn two_chart_sheet() -> MeshEditBuffers {
    const CELLS: u16 = 8;
    const COLUMNS: u16 = 5;
    let mut vertices = Vec::new();
    for (left, first_u, color) in [
        (-4.0_f32, 0.0_f32, [200, 40, 40, 255]),
        (0.0, 0.6, [40, 40, 200, 255]),
    ] {
        for row in 0..=CELLS {
            for column in 0..COLUMNS {
                let (x, y) = (f32::from(column), f32::from(row));
                let mut vertex = EditVertex::at([left + x, y - 4.0, 0.0]);
                vertex.uv = [first_u + x * 0.1, y / f32::from(CELLS)];
                vertex.color = color;
                vertices.push(vertex);
            }
        }
    }
    let mut indices = Vec::new();
    let (cells, columns) = (u32::from(CELLS), u32::from(COLUMNS));
    for chart in 0..2 {
        for row in 0..cells {
            for column in 0..columns - 1 {
                let a = chart * columns * (cells + 1) + row * columns + column;
                let (b, c, d) = (a + 1, a + columns, a + columns + 1);
                indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Edges with a face on one side only, matched by position.
fn open_edge_count(vertices: &[EditVertex], indices: &[u32]) -> usize {
    let mut edges = std::collections::HashMap::new();
    for face in indices.as_chunks::<3>().0 {
        let corners = face.map(|corner| vertices[corner as usize].position.map(f32::to_bits));
        for (from, to) in [(0, 1), (1, 2), (2, 0)] {
            let key = (
                corners[from].min(corners[to]),
                corners[from].max(corners[to]),
            );
            *edges.entry(key).or_insert(0_usize) += 1;
        }
    }
    edges.values().filter(|&&faces| faces == 1).count()
}

#[test]
fn sculpt_splits_keep_every_face_inside_its_texture_chart() {
    let buffers = two_chart_sheet();
    assert_eq!(open_edge_count(&buffers.vertices, &buffers.indices), 32);
    let mut session = BrushSession::prepare(&buffers).expect("a two-chart sheet can be sculpted");
    for _ in 0..12 {
        session.apply_dab(
            test_support::BrushStroke {
                center: [0.0, 0.0, 0.0],
                radius_mm: 2.0,
                strength: 0.8,
                view_dir: [0.0, 0.0, -1.0],
            },
            BrushMode::Add,
            SculptTip::Ball,
            None,
            test_support::DabDose::FULL_DOSE,
        );
    }
    session.finish_stroke();

    let on_seam = session.vertices()[buffers.vertices.len()..]
        .iter()
        .filter(|vertex| vertex.position[0].abs() < 1.0e-3)
        .count();
    assert!(on_seam > 0, "the stroke must split edges on the seam");
    for face in session.indices().as_chunks::<3>().0 {
        let corners = face.map(|corner| session.vertices()[corner as usize]);
        let left = corners.iter().all(|corner| corner.uv[0] < 0.401);
        let right = corners.iter().all(|corner| corner.uv[0] > 0.599);
        assert!(
            left || right,
            "a face reaches across the seam: {:?}",
            corners.map(|corner| (corner.position, corner.uv))
        );
        assert!(
            corners
                .iter()
                .all(|corner| corner.color == corners[0].color),
            "a face mixes the colors of both charts: {:?}",
            corners.map(|corner| corner.color)
        );
    }
    assert_eq!(
        open_edge_count(session.vertices(), session.indices()),
        32,
        "the seam must stay closed"
    );
}
