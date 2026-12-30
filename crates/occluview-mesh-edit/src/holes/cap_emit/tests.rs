use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_holes};

#[test]
fn audit_mesh_edit_072_1_self_intersecting_planar_rim_is_refused() {
    let n = 5_usize;
    let mut vertices: Vec<EditVertex> = (0..n)
        .map(|k| {
            let angle = std::f32::consts::TAU * (2.0 * k as f32) / n as f32;
            EditVertex::at([angle.cos(), angle.sin(), 0.0])
        })
        .collect();
    vertices.push(EditVertex::at([0.0, 0.0, -1.0]));
    let apex = n as u32;
    let n_u32 = n as u32;
    let mut indices = Vec::new();
    for i in 0..n_u32 {
        indices.extend_from_slice(&[apex, i, (i + 1) % n_u32]);
    }
    let mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    let result = fill_holes(
        &mesh,
        None,
        MeshEditOptions {
            protect_scan_border: false,
            ..MeshEditOptions::default()
        },
    )
    .expect("hole filling runs");
    assert_eq!(
        result.report.filled_holes, 0,
        "a self-intersecting rim must not be capped"
    );
    assert_eq!(result.report.skipped_damaged_rims, 1);
}
