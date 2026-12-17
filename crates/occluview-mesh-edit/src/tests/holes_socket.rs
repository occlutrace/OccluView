//! Socket capping end to end: lasso delete, interpolated caps, and rim healing.

#![expect(
    clippy::many_single_char_names,
    reason = "grid, dome and polygon fixtures use single-letter coordinates and indices"
)]

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use crate::holes::cleanup::heal_boundary_rims;
use crate::holes::fill_holes;
use crate::ops::delete_crop::delete_selected_faces;
use crate::tests::open_edge_count;
use crate::{EditVertex, FaceSelection, MeshEditBuffers, MeshEditOptions, MeshTopology};

#[test]
fn selected_rim_cleanup_preserves_an_unmarked_degenerate_face() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([5.0, 0.0, 0.0]),
            EditVertex::at([6.0, 0.0, 0.0]),
            EditVertex::at([10.0, 0.0, 0.0]),
            EditVertex::at([11.0, 0.0, 0.0]),
            EditVertex::at([10.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2, 3, 3, 4, 5, 6, 7],
        topology: MeshTopology::TriangleMesh,
    };
    let selection = FaceSelection::new(vec![true, false, false]);
    let healed =
        heal_boundary_rims(&mesh, Some(&selection)).expect("the marked lone face is cleaned");
    assert_eq!(healed.keep, vec![false, true, true]);
    assert_eq!(healed.mesh.indices, vec![3, 3, 4, 5, 6, 7]);
    assert_eq!(healed.mesh.vertices, mesh.vertices);
}

/// A clean rim at 1e30 mm from the origin, either sign, is still a clean rim.
#[test]
fn far_boundary_healing_contract_regression() {
    for offset in [1.0e30_f32, -1.0e30] {
        let mesh = MeshEditBuffers {
            vertices: vec![
                EditVertex::at([offset, 0.0, 0.0]),
                EditVertex::at([offset, 1.0, 0.0]),
                EditVertex::at([offset, 1.0, 1.0]),
                EditVertex::at([offset, 0.0, 1.0]),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            topology: MeshTopology::TriangleMesh,
        };
        assert!(
            heal_boundary_rims(&mesh, None).is_none(),
            "clean rim stays intact"
        );
    }
}

#[test]
fn far_origin_cap_generation_stays_finite() {
    let rim_len = 16usize;
    let mut vertices = vec![EditVertex::at([1.0e38_f32, 0.0, 0.0])];
    for index in 0..rim_len {
        let theta = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
        vertices.push(EditVertex::at([1.0e38_f32, theta.cos(), theta.sin()]));
    }
    let mut indices = Vec::new();
    for index in 0..rim_len {
        let a = 1 + index as u32;
        let b = 1 + ((index + 1) % rim_len) as u32;
        indices.extend_from_slice(&[0, a, b]);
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
    .expect("far-origin hole fill must complete");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert!(result.mesh.indices.len() > mesh.indices.len());
    for vertex in &result.mesh.vertices {
        assert!(vertex.position.iter().all(|value| value.is_finite()));
        assert!(vertex.normal.iter().all(|value| value.is_finite()));
    }
}

fn dome_with_tooth(nu: usize, nv: usize) -> MeshEditBuffers {
    let (width, depth, vault) = (20.0_f32, 14.0_f32, 6.0_f32);
    let (tooth_cx, tooth_r, tooth_h) = (0.15_f32, 0.26_f32, 2.4_f32);
    let mut vertices = Vec::with_capacity(nu * nv);
    for j in 0..nv {
        for i in 0..nu {
            let u = i as f32 / (nu - 1) as f32;
            let v = j as f32 / (nv - 1) as f32;
            let x = (u - 0.5) * width;
            let y = (v - 0.5) * depth;
            let mut z = -vault * (u - 0.5) * (u - 0.5) * 4.0;
            let du = u - 0.5 - tooth_cx;
            let dv = v - 0.5;
            z += tooth_h * (-(du * du + dv * dv) / (tooth_r * tooth_r)).exp();
            vertices.push(EditVertex::at([x, y, z]));
        }
    }
    let mut indices = Vec::with_capacity((nu - 1) * (nv - 1) * 6);
    let idx = |i: usize, j: usize| (j * nu + i) as u32;
    for j in 0..nv - 1 {
        for i in 0..nu - 1 {
            indices.extend_from_slice(&[idx(i, j), idx(i + 1, j), idx(i + 1, j + 1)]);
            indices.extend_from_slice(&[idx(i, j), idx(i + 1, j + 1), idx(i, j + 1)]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

fn lasso_delete_mask(mesh: &MeshEditBuffers) -> Vec<bool> {
    let (cx, cy) = (0.15_f32 * 20.0, 0.0_f32);
    let segs = 220;
    let poly: Vec<[f32; 2]> = (0..segs)
        .map(|k| {
            let a = k as f32 / segs as f32 * std::f32::consts::TAU;
            // Deterministic jitter so the lasso edge is not a perfect circle.
            let n = ((k as f32 * 12.9898).sin() * 43758.547).fract();
            let r = 3.2 * (0.90 + 0.14 * n);
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect();
    let inside = |p: [f32; 2]| -> bool {
        let mut hit = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (yi, yj) = (poly[i][1], poly[j][1]);
            if ((yi > p[1]) != (yj > p[1]))
                && (p[0] < (poly[j][0] - poly[i][0]) * (p[1] - yi) / (yj - yi) + poly[i][0])
            {
                hit = !hit;
            }
            j = i;
        }
        hit
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let c = tri
                .iter()
                .map(|&i| Vec3::from_array(mesh.vertices[i as usize].position))
                .sum::<Vec3>()
                / 3.0;
            inside([c.x, c.y])
        })
        .collect()
}

/// Faces touching a socket boundary vertex; the sheet border stays unmarked.
fn rim_selection_mask(mesh: &MeshEditBuffers) -> Vec<bool> {
    let mut directed: HashSet<(u32, u32)> = HashSet::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        for e in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            directed.insert(e);
        }
    }
    // Reaches past the lasso but stays inside the sheet border.
    let near_socket = |vertex: u32| {
        let [x, y, _] = mesh.vertices[vertex as usize].position;
        (x - 3.0).hypot(y) < 5.0
    };
    let mut boundary_vertex = vec![false; mesh.vertices.len()];
    for &(a, b) in &directed {
        if !directed.contains(&(b, a)) && near_socket(a) && near_socket(b) {
            boundary_vertex[a as usize] = true;
            boundary_vertex[b as usize] = true;
        }
    }
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.iter().any(|&i| boundary_vertex[i as usize]))
        .collect()
}

/// The socket closes watertight with no damaged rims.
#[test]
fn tooth_socket_close_heals_nicks_and_closes_the_socket() {
    let mesh = dome_with_tooth(140, 80);
    let del = FaceSelection::new(lasso_delete_mask(&mesh));
    let deleted = delete_selected_faces(
        &mesh,
        &del,
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("delete");
    assert!(
        open_edge_count(&deleted.mesh) > 0,
        "the delete must open the socket"
    );

    let rim = FaceSelection::new(rim_selection_mask(&deleted.mesh));
    let closed = fill_holes(
        &deleted.mesh,
        Some(&rim),
        MeshEditOptions {
            compact_vertices: true,
            heal_boundary_rims: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("close");

    assert_eq!(
        closed.report.skipped_damaged_rims, 0,
        "no rim may be refused as damaged after healing"
    );
    assert!(
        closed.report.healed_rims > 0,
        "the jagged cut leaves needle nicks that must be healed"
    );
    assert!(closed.report.filled_holes >= 1, "the socket must close");
    assert_eq!(
        open_edge_count(&closed.mesh),
        open_edge_count(&mesh),
        "the socket must close watertight, and only the sheet's border stay open"
    );
}

#[test]
fn heal_boundary_rims_drops_lone_triangles_and_leaves_clean_meshes_alone() {
    let good = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([1.0, 1.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([5.0, 5.0, 0.0]),
            EditVertex::at([6.0, 5.0, 0.0]),
            EditVertex::at([5.0, 6.0, 0.0]),
        ],
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6],
        topology: MeshTopology::TriangleMesh,
    };
    let outcome = heal_boundary_rims(&good, None).expect("the lone triangle is a defect to heal");
    assert!(outcome.healed >= 1, "at least the lone triangle is healed");
    assert_eq!(
        outcome.mesh.triangle_count(),
        2,
        "the lone triangle is dropped, the quad kept"
    );
    assert_eq!(outcome.keep, vec![true, true, false]);

    let tetra = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
            EditVertex::at([0.0, 0.0, 1.0]),
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2],
        topology: MeshTopology::TriangleMesh,
    };
    assert!(
        heal_boundary_rims(&tetra, None).is_none(),
        "a clean closed mesh must not be altered"
    );
}

#[test]
fn close_holes_without_healing_refuses_lone_triangle_nick() {
    let mesh = MeshEditBuffers {
        vertices: vec![
            EditVertex::at([0.0, 0.0, 0.0]),
            EditVertex::at([1.0, 0.0, 0.0]),
            EditVertex::at([0.0, 1.0, 0.0]),
        ],
        indices: vec![0, 1, 2],
        topology: MeshTopology::TriangleMesh,
    };
    let options = MeshEditOptions {
        protect_scan_border: false,
        ..MeshEditOptions::default()
    };
    let report = fill_holes(&mesh, None, options).expect("fill").report;
    assert_eq!(report.healed_rims, 0, "default options must not heal");
    assert_eq!(report.skipped_damaged_rims, 1, "the rim reaches the capper");
    // The only candidate cap is the reverse twin, which is refused, so none is filled.
    assert_eq!(report.filled_holes, 0);
}

#[test]
fn tooth_socket_close_is_deterministic() {
    let mesh = dome_with_tooth(120, 70);
    let del = FaceSelection::new(lasso_delete_mask(&mesh));
    let deleted = delete_selected_faces(
        &mesh,
        &del,
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("delete");
    let rim = FaceSelection::new(rim_selection_mask(&deleted.mesh));
    let opts = MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    };
    let a = fill_holes(&deleted.mesh, Some(&rim), opts).expect("close a");
    let b = fill_holes(&deleted.mesh, Some(&rim), opts).expect("close b");
    assert_eq!(a.mesh.indices, b.mesh.indices);
    assert_eq!(a.mesh.vertices, b.mesh.vertices);
    assert_eq!(a.report, b.report);
}

fn cut_dome_with_large_hole() -> MeshEditBuffers {
    let (nu, nv) = (160, 110);
    let mesh = dome_with_tooth(nu, nv);
    let (hole_x, hole_y, hole_r) = (0.15_f32 * 20.0, 0.0_f32, 3.4_f32);
    let mask: Vec<bool> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let c = (Vec3::from_array(mesh.vertices[t[0] as usize].position)
                + Vec3::from_array(mesh.vertices[t[1] as usize].position)
                + Vec3::from_array(mesh.vertices[t[2] as usize].position))
                / 3.0;
            let (dx, dy) = (c.x - hole_x, c.y - hole_y);
            (dx * dx + dy * dy).sqrt() < hole_r
        })
        .collect();
    let selection = FaceSelection::new(mask);
    let cut = delete_selected_faces(&mesh, &selection, MeshEditOptions::default())
        .expect("cut a round hole")
        .mesh;

    let mut edge_use: HashMap<(u32, u32), i32> = HashMap::new();
    for t in cut.indices.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edge_use.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let hole_rim_edges = edge_use
        .iter()
        .filter(|&(&(a, b), &count)| {
            let mid = (Vec3::from_array(cut.vertices[a as usize].position)
                + Vec3::from_array(cut.vertices[b as usize].position))
                * 0.5;
            let (dx, dy) = (mid.x - hole_x, mid.y - hole_y);
            count == 1 && (dx * dx + dy * dy).sqrt() < hole_r * 1.5
        })
        .count();
    assert!(
        hole_rim_edges > 200,
        "fixture must produce a >200-edge rim, got {hole_rim_edges}"
    );
    cut
}

fn maximum_cap_seam_angle(mesh: &MeshEditBuffers, input_triangles: usize) -> f32 {
    let positions: Vec<Vec3> = mesh
        .vertices
        .iter()
        .map(|v| Vec3::from_array(v.position))
        .collect();
    let normal = |t: &[u32]| -> Vec3 {
        let [a, b, c] = [
            positions[t[0] as usize],
            positions[t[1] as usize],
            positions[t[2] as usize],
        ];
        (b - a).cross(c - a).normalize_or_zero()
    };
    let mut owners: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (index, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            owners.entry((a.min(b), a.max(b))).or_default().push(index);
        }
    }
    let mut worst = 0.0_f32;
    for slots in owners.values() {
        let [t1, t2] = match slots.as_slice() {
            [t1, t2] => [*t1, *t2],
            _ => continue,
        };
        if t1 < input_triangles && t2 < input_triangles {
            continue; // Seams between original faces are not the cap's doing.
        }
        let (n1, n2) = (
            normal(&mesh.indices[t1 * 3..t1 * 3 + 3]),
            normal(&mesh.indices[t2 * 3..t2 * 3 + 3]),
        );
        if n1 == Vec3::ZERO || n2 == Vec3::ZERO {
            continue;
        }
        let angle = n1.dot(n2).clamp(-1.0, 1.0).acos().to_degrees();
        worst = worst.max(angle);
    }
    worst
}

#[test]
fn large_rim_gets_interpolated_cap_without_spikes() {
    let cut = cut_dome_with_large_hole();
    let input_vertices = cut.vertices.len();
    let input_triangles = cut.triangle_count();
    let result = fill_holes(&cut, None, MeshEditOptions::default()).expect("large-rim fill");
    assert_eq!(result.report.filled_holes, 1, "the hole must close");
    assert_eq!(
        result.report.skipped_border_rims, 1,
        "the sheet border must stay open"
    );
    assert!(
        result.mesh.vertices.len() > input_vertices,
        "an interpolated cap generates interior vertices; a membrane generates none"
    );
    let worst = maximum_cap_seam_angle(&result.mesh, input_triangles);
    assert!(
        worst < 45.0,
        "cap/seam dihedral must stay spike-free, worst was {worst:.1} degrees"
    );
}
