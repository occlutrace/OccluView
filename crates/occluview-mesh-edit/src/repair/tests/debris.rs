use super::*;

#[test]
fn debris_extent_threshold_is_scale_independent() {
    for diameter_fraction in [0.001, 0.1] {
        for scale in [1.0e-25_f32, 1.0, 1.0e20] {
            let mut input = grid(10);
            let base = input.vertices.len() as u32;
            input.vertices.extend([
                v([10.0, 0.0, 0.0]),
                v([10.1, 0.0, 0.0]),
                v([10.0, 0.1, 0.0]),
            ]);
            input.indices.extend([base, base + 1, base + 2]);
            for vertex in &mut input.vertices {
                vertex.position = vertex.position.map(|coordinate| coordinate * scale);
            }
            let result = repair_mesh(
                &input,
                RepairOptions {
                    exact_weld_only: true,
                    debris_diameter_fraction: diameter_fraction,
                    ..RepairOptions::default()
                },
            )
            .unwrap();
            // The speck diagonal is about 1% of the whole diagonal and 1 face is under
            // 2% of the largest component, so 0.001 keeps it and 0.1 drops it.
            let should_remove = diameter_fraction > 0.01;
            assert_eq!(
                result.report.removed_debris_components,
                usize::from(should_remove),
                "debris extent must stay relative at scale {scale}, fraction {diameter_fraction}"
            );
            assert_eq!(
                result.mesh.triangle_count(),
                input.triangle_count() - usize::from(should_remove)
            );
        }
    }
}

#[test]
fn tiny_distant_speck_is_dropped_as_debris() {
    // The big component must dwarf the speck: 1 face < 2% of 162 faces and
    // the speck extent < 10% of the whole-mesh diagonal.
    let mut littered = grid(10);
    let base = littered.vertices.len() as u32;
    littered.vertices.push(v([100.0, 100.0, 100.0]));
    littered.vertices.push(v([100.001, 100.0, 100.0]));
    littered.vertices.push(v([100.0, 100.001, 100.0]));
    littered
        .indices
        .extend_from_slice(&[base, base + 1, base + 2]);
    let result = repair(&littered);
    assert_eq!(result.report.removed_debris_components, 1);
    assert_eq!(result.report.removed_debris_triangles, 1);
    assert_eq!(result.report.removed_unreferenced_vertices, 3);
    assert_eq!(result.mesh.triangle_count(), 162);
}

#[test]
fn speck_connected_by_an_edge_is_kept() {
    let mut sheet = grid(10);
    let apex = sheet.vertices.len() as u32;
    sheet.vertices.push(v([0.5, -0.5, 0.0]));
    sheet.indices.extend_from_slice(&[1, 0, apex]);
    let result = repair(&sheet);
    assert_eq!(result.report.removed_debris_components, 0);
    assert_eq!(result.report.removed_debris_triangles, 0);
    assert_eq!(result.mesh.triangle_count(), 163);
}
