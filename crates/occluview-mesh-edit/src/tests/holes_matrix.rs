//! Fill-holes scenarios: pinches, shared rims, seams, pinholes, blending, termination.

use std::collections::HashSet;

use glam::Vec3;

use crate::tests::open_edge_count;
use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_holes};

mod limits;

fn v(p: [f32; 3]) -> EditVertex {
    EditVertex::at(p)
}

fn tri_mesh(vertices: Vec<EditVertex>, indices: Vec<u32>) -> MeshEditBuffers {
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn directed_edges(indices: &[u32]) -> HashSet<(u32, u32)> {
    let mut directed = HashSet::new();
    for triangle in indices.as_chunks::<3>().0 {
        for edge in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            directed.insert(edge);
        }
    }
    directed
}

/// Boundary edges with nonzero length; zero-length junction cracks are tolerated.
fn positive_length_boundary_edges(mesh: &MeshEditBuffers) -> usize {
    let directed = directed_edges(&mesh.indices);
    directed
        .iter()
        .filter(|(a, b)| !directed.contains(&(*b, *a)))
        .filter(|(a, b)| mesh.vertices[*a as usize].position != mesh.vertices[*b as usize].position)
        .count()
}

fn push_bowl(
    vertices: &mut Vec<EditVertex>,
    indices: &mut Vec<u32>,
    rim: [[f32; 3]; 4],
    apex: [f32; 3],
) {
    let base = vertices.len() as u32;
    for corner in rim {
        vertices.push(v(corner));
    }
    vertices.push(v(apex));
    let apex_index = base + 4;
    for i in 0..4u32 {
        let a = base + i;
        let b = base + (i + 1) % 4;
        indices.extend_from_slice(&[apex_index, a, b]);
    }
}

fn guard_off() -> MeshEditOptions {
    MeshEditOptions {
        protect_scan_border: false,
        ..MeshEditOptions::default()
    }
}

/// Open spherical band with four punched holes, a pinch on the larger rim, and a
/// self-crossing island; the smaller open rim closes as a hole.
fn textured_scan_shell() -> (MeshEditBuffers, usize) {
    let radius = 40.0_f32;
    let sectors = 220_usize;
    let rings = 60_usize;
    let theta0 = 0.12_f32;
    let theta1 = 1.25_f32;

    let mut vertices = Vec::new();
    let mut grid: Vec<Vec<u32>> = Vec::new();
    for ri in 0..=rings {
        let theta = theta0 + (theta1 - theta0) * (ri as f32 / rings as f32);
        let mut row = Vec::new();
        for si in 0..sectors {
            let phi = std::f32::consts::TAU * (si as f32) / (sectors as f32);
            row.push(vertices.len() as u32);
            vertices.push(v([
                radius * theta.sin() * phi.cos(),
                radius * theta.cos(),
                radius * theta.sin() * phi.sin(),
            ]));
        }
        grid.push(row);
    }

    // Hole tuple: ring, sector, requested perimeter in mm.
    let hole_centers = [
        (12_usize, 30_usize, 3.0_f32),
        (20, 90, 10.0),
        (32, 150, 25.0),
        (44, 40, 60.0),
    ];

    let position = |ri: usize, si: usize| -> Vec3 {
        Vec3::from_array(vertices[grid[ri][si] as usize].position)
    };

    let mut removed: HashSet<(usize, usize)> = HashSet::new();
    let mut mark_hole = |ri0: usize, si0: usize, perimeter_mm: f32| {
        let alpha = perimeter_mm / (std::f32::consts::TAU * radius);
        let chord_limit = 2.0 * radius * (alpha * 0.5).sin();
        let center = position(ri0, si0);
        for ri in 0..rings {
            for si in 0..sectors {
                let corner = position(ri, si);
                if (corner - center).length() < chord_limit {
                    removed.insert((ri, si));
                }
            }
        }
    };
    for &(ri, si, perimeter) in &hole_centers {
        mark_hole(ri, si, perimeter);
    }

    // Dropping [a, c, b] leaves a hole touching the border at one vertex.
    let pinch_cell = (rings - 1, 200_usize);

    let mut indices = Vec::new();
    for ri in 0..rings {
        for si in 0..sectors {
            let s1 = (si + 1) % sectors;
            let a = grid[ri][si];
            let b = grid[ri][s1];
            let c = grid[ri + 1][s1];
            let d = grid[ri + 1][si];
            if removed.contains(&(ri, si)) {
                continue;
            }
            // Outward winding for the +Y cap.
            indices.extend_from_slice(&[a, d, c]);
            if !(ri == pinch_cell.0 && si == pinch_cell.1) {
                indices.extend_from_slice(&[a, c, b]);
            }
        }
    }

    // Self-crossing rim: non-simple, must be refused.
    let base = vertices.len() as u32;
    for p in [
        [70.0, 0.0, 0.0],
        [71.0, 1.0, 0.0],
        [71.0, 0.0, 0.0],
        [70.0, 1.0, 0.0],
        [70.5, 0.5, -1.0],
    ] {
        vertices.push(v(p));
    }
    for (x, y) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
        indices.extend_from_slice(&[base + 4, base + x, base + y]);
    }

    let expected_filled_holes = hole_centers.len() + 2;
    (tri_mesh(vertices, indices), expected_filled_holes)
}

#[test]
fn textured_scan_default_closes_all_interior_holes_and_protects_the_border() {
    let (mesh, expected_filled_holes) = textured_scan_shell();
    let result = fill_holes(&mesh, None, MeshEditOptions::default()).expect("textured scan fill");

    assert_eq!(
        result.report.filled_holes, expected_filled_holes,
        "every interior hole must close by default"
    );
    assert_eq!(result.report.skipped_border_rims, 1, "only the scan border");
    assert_eq!(result.report.skipped_damaged_rims, 1, "hourglass island");
    assert_eq!(result.report.skipped_oversize_rims, 0);
    assert_eq!(
        result.report.warnings.len(),
        result.report.skipped_border_rims
            + result.report.skipped_oversize_rims
            + result.report.skipped_damaged_rims,
        "one warning per skipped loop, whatever the reason"
    );

    let sectors = 220;
    assert_eq!(
        positive_length_boundary_edges(&result.mesh),
        sectors + 4,
        "border stays open, hourglass stays open, nothing else"
    );
}

#[test]
fn textured_scan_optional_mm_restraint_still_limits_large_holes() {
    let (mesh, _) = textured_scan_shell();
    let restrained = MeshEditOptions {
        max_rim_perimeter_mm: Some(15.0),
        ..MeshEditOptions::default()
    };
    let result = fill_holes(&mesh, None, restrained).expect("restrained fill");

    assert_eq!(result.report.filled_holes, 3);
    assert_eq!(result.report.skipped_oversize_rims, 3);
    assert_eq!(result.report.skipped_border_rims, 1);
}

#[test]
fn three_fans_meeting_at_one_vertex_all_close() {
    let mut vertices = vec![v([0.0, 0.0, 0.0])];
    let mut indices = Vec::new();
    for k in 0..3 {
        let angle = std::f32::consts::TAU * (k as f32) / 3.0;
        let (s, c) = angle.sin_cos();
        let base = vertices.len() as u32;
        let corners = [[c, s, 0.0], [c - s, s + c, 0.0], [-s, c, 0.0]];
        for corner in corners {
            vertices.push(v(corner));
        }
        #[expect(
            clippy::manual_midpoint,
            reason = "preserve established last-bit geometry fixture"
        )]
        vertices.push(v([0.5 * (c - s), 0.5 * (s + c), 1.0]));
        let apex = base + 3;
        let ring = [0, base, base + 1, base + 2];
        for i in 0..4 {
            let a = ring[i];
            let b = ring[(i + 1) % 4];
            indices.extend_from_slice(&[apex, a, b]);
        }
    }
    let mesh = tri_mesh(vertices, indices);

    let split =
        crate::topology::pinch::split_boundary_pinch_vertices(&mesh, None).expect("pinch split");
    let (_, split_count) = split.expect("the shared vertex splits");
    assert_eq!(split_count, 1, "one junction vertex, split into three fans");

    let result = fill_holes(&mesh, None, guard_off()).expect("three-fan fill");
    assert_eq!(result.report.filled_holes, 3);
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn two_holes_joined_through_a_shared_interior_edge_close_as_one() {
    // The shared edge is properly wound, so both openings form one six-edge hole.
    let mut vertices = vec![
        v([0.0, 0.0, 0.0]),
        v([1.0, 0.0, 0.0]),
        v([1.0, 1.0, 0.0]),
        v([0.0, 1.0, 0.0]),
        v([1.0, -1.0, 0.0]),
        v([0.0, -1.0, 0.0]),
    ];
    let mut indices = Vec::new();
    vertices.push(v([0.5, 0.5, 1.0]));
    let apex_a = 6;
    for (x, y) in [(0u32, 1u32), (1, 2), (2, 3), (3, 0)] {
        indices.extend_from_slice(&[apex_a, x, y]);
    }
    vertices.push(v([0.5, -0.5, 1.0]));
    let apex_b = 7;
    for (x, y) in [(1u32, 0u32), (0, 5), (5, 4), (4, 1)] {
        indices.extend_from_slice(&[apex_b, x, y]);
    }
    let mesh = tri_mesh(vertices, indices);

    let result = fill_holes(&mesh, None, guard_off()).expect("joined-hole fill");
    assert_eq!(result.report.filled_holes, 1, "one composite hole");
    assert!(result.report.warnings.is_empty());
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn tiny_rims_of_three_four_and_five_edges_close_watertight() {
    let tetra = tri_mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.5, 1.0, 0.0]),
            v([0.5, 0.5, 1.0]),
        ],
        vec![3, 1, 0, 3, 2, 1, 3, 0, 2],
    );
    let result = fill_holes(&tetra, None, guard_off()).expect("tetra fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(open_edge_count(&result.mesh), 0);

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    push_bowl(
        &mut vertices,
        &mut indices,
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
        [0.5, 0.5, 1.0],
    );
    let bowl = tri_mesh(vertices, indices);
    let result = fill_holes(&bowl, None, guard_off()).expect("bowl fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(open_edge_count(&result.mesh), 0);

    let mut vertices = Vec::new();
    for i in 0..5 {
        let t = std::f32::consts::TAU * (i as f32) / 5.0;
        vertices.push(v([t.cos(), t.sin(), 0.0]));
    }
    vertices.push(v([0.0, 0.0, 1.0]));
    let mut indices = Vec::new();
    for i in 0..5u32 {
        indices.extend_from_slice(&[5, i, (i + 1) % 5]);
    }
    let penta = tri_mesh(vertices, indices);
    let result = fill_holes(&penta, None, guard_off()).expect("pentagon fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn unwelded_duplicate_position_seam_closes_watertight() {
    // A duplicated rim position re-routes the boundary loop over the apex.
    let mut mesh = {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        push_bowl(
            &mut vertices,
            &mut indices,
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            [0.5, 0.5, 1.0],
        );
        tri_mesh(vertices, indices)
    };
    let copy = mesh.vertices[1];
    mesh.vertices.push(copy);
    let duplicate = (mesh.vertices.len() - 1) as u32;
    let slot = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .position(|t| *t == [4, 1, 2])
        .expect("triangle present")
        * 3
        + 1;
    mesh.indices[slot] = duplicate;

    let result = fill_holes(&mesh, None, guard_off()).expect("soup fill");
    // The projection self-overlaps, so the minimum-weight fallback closes the rim.
    assert_eq!(result.report.filled_holes, 1, "seam slit closes");
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert_eq!(open_edge_count(&result.mesh), 0);
}

#[test]
fn rim_with_duplicate_position_but_distinct_indices_on_one_loop_still_closes() {
    // Two distinct indices at one position must not weld or panic.
    let mut vertices = Vec::new();
    for i in 0..8 {
        let t = std::f32::consts::TAU * (i as f32) / 8.0;
        vertices.push(v([t.cos(), t.sin(), 0.1 * (2.0 * t).sin()]));
    }
    vertices.push(vertices[0]);
    vertices.push(v([0.0, 0.0, -1.5]));
    let apex = 9u32;
    let ring: [u32; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
    let mut indices = Vec::new();
    for i in 0..9_usize {
        let a = ring[i];
        let b = ring[(i + 1) % 9];
        indices.extend_from_slice(&[apex, a, b]);
    }
    let mesh = tri_mesh(vertices, indices);
    let result = fill_holes(&mesh, None, guard_off()).expect("dup-position rim fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(open_edge_count(&result.mesh), 0);
}
