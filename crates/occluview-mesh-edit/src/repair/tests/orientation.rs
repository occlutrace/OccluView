use super::*;

#[test]
fn translated_closed_components_keep_outward_winding() {
    let mut seed = 0x9e37_79b9_u32;
    // Translations up to about 4.3e9 mm, where the f32 step reaches 512 mm: the volume test in `repair` still has to choose the outward side.
    for _ in 0..64 {
        let mut translation = [0.0; 3];
        for lane in &mut translation {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *lane = f32::from((seed >> 16) as u16) * 65_536.0;
        }
        let size = 512.0;
        let mut tetra = mesh(
            vec![
                v(translation),
                v([translation[0] + size, translation[1], translation[2]]),
                v([translation[0], translation[1] + size, translation[2]]),
                v([translation[0], translation[1], translation[2] + size]),
            ],
            vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        );
        for inward in [false, true] {
            if inward {
                for triangle in tetra.indices.as_chunks_mut::<3>().0 {
                    triangle.swap(1, 2);
                }
            }
            let result = repair_mesh(&tetra, RepairOptions::default()).unwrap();
            let origin = DVec3::from_array(translation.map(f64::from));
            let volume: f64 = result
                .mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| {
                    let a = position_f64(&result.mesh, tri[0]) - origin;
                    let b = position_f64(&result.mesh, tri[1]) - origin;
                    let c = position_f64(&result.mesh, tri[2]) - origin;
                    a.dot(b.cross(c))
                })
                .sum();
            assert!(
                volume > 0.0,
                "repair must face outward at {translation:?}, inward={inward}"
            );
        }
    }
}

#[test]
fn seeded_nonmanifold_repairs_preserve_positions_and_valid_topology() {
    let mut seed = 0x7fa3_914d_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed >> 16
    };
    for scale in [1.0e-25_f32, 1.0, 1.0e20] {
        for _ in 0..16 {
            let vertices = (0..32)
                .map(|_| v(std::array::from_fn(|_| f32::from(next() as u16) * scale)))
                .collect::<Vec<_>>();
            let indices = (0..96)
                .flat_map(|_| [next() % 32, next() % 32, next() % 32])
                .collect();
            let source = mesh(vertices, indices);
            let result = repair_mesh(
                &source,
                RepairOptions {
                    exact_weld_only: true,
                    tiny_hole_max_edges: 1,
                    debris_face_fraction: 0.0,
                    ..RepairOptions::default()
                },
            )
            .unwrap();
            assert!(
                !result.mesh.indices.is_empty(),
                "random triangles must survive repair"
            );
            let mut edges = std::collections::BTreeMap::new();
            let mut faces = std::collections::BTreeSet::new();
            for face in result.mesh.indices.as_chunks::<3>().0 {
                let mut key = *face;
                key.sort_unstable();
                assert!(key[0] < key[1] && key[1] < key[2]);
                assert!(faces.insert(key), "duplicate output face");
                for [a, b] in [[face[0], face[1]], [face[1], face[2]], [face[2], face[0]]] {
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|&count| count <= 2));
            for vertex in &result.mesh.vertices {
                assert!(vertex.position.iter().all(|value| value.is_finite()));
                assert!(vertex.normal.iter().all(|value| value.is_finite()));
                assert!(source
                    .vertices
                    .iter()
                    .any(|original| original.position == vertex.position));
            }
            assert_eq!(
                result,
                repair_mesh(
                    &source,
                    RepairOptions {
                        exact_weld_only: true,
                        tiny_hole_max_edges: 1,
                        debris_face_fraction: 0.0,
                        ..RepairOptions::default()
                    }
                )
                .unwrap(),
                "repair must be deterministic"
            );
        }
    }
}

#[test]
fn minority_flipped_faces_are_reoriented() {
    let mut flipped = cube();
    for triangle in [0, 3, 7] {
        flip_triangle(&mut flipped, triangle);
    }
    let result = repair(&flipped);
    assert_eq!(result.report.reoriented_triangles, 3);
    assert_eq!(result.report.flipped_components, 0);
    assert!(directed_edges_are_unique(&result.mesh));
    assert!(signed_volume(&result.mesh) > 0.0);
}

#[test]
fn inside_out_cube_is_flipped_outward() {
    let mut inverted = cube();
    for triangle in 0..12 {
        flip_triangle(&mut inverted, triangle);
    }
    let result = repair(&inverted);
    assert_eq!(result.report.flipped_components, 1);
    assert_eq!(result.report.reoriented_triangles, 0);
    assert!(signed_volume(&result.mesh) > 0.0);
}

#[test]
fn mixed_component_winding_is_reported_as_one_component_flip() {
    let mut mixed = cube();
    for triangle in (0..12).filter(|&triangle| triangle != 5) {
        flip_triangle(&mut mixed, triangle);
    }
    let result = repair(&mixed);
    assert_eq!(result.report.flipped_components, 1);
    assert_eq!(result.report.reoriented_triangles, 0);
    assert!(signed_volume(&result.mesh) > 0.0);
}

#[test]
fn open_sheet_gets_majority_fix_but_never_volume_flip() {
    let mut sheet = grid(10);
    flip_triangle(&mut sheet, 0);
    let result = repair(&sheet);
    assert_eq!(result.report.reoriented_triangles, 1);
    assert_eq!(result.report.flipped_components, 0);
    assert!(directed_edges_are_unique(&result.mesh));
    assert_eq!(result.report.filled_holes, 0);
    assert_eq!(result.report.open_rims_left, 1);
}
