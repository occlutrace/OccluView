//! Close Holes on STL triangle soup: every triangle owns its corners, so every
//! edge is a boundary until the mesh is welded. The fixtures build a closed
//! solid, explode it to soup, punch holes, and check counts, closure,
//! determinism and color seams.

// Torus grid loops use i, j, u, v.
#![allow(clippy::many_single_char_names)]

use crate::holes::fill_holes;
use crate::topology::weld_soup_topology;
use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology};
use glam::Vec3;
use std::collections::HashSet;

/// Closed, watertight torus as a welded indexed mesh; it has no boundary.
fn torus(nu: usize, nv: usize, big_r: f32, small_r: f32) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(nu * nv);
    for j in 0..nv {
        for i in 0..nu {
            let u = i as f32 / nu as f32 * std::f32::consts::TAU;
            let v = j as f32 / nv as f32 * std::f32::consts::TAU;
            let ring = big_r + small_r * v.cos();
            vertices.push(EditVertex::at([
                ring * u.cos(),
                ring * u.sin(),
                small_r * v.sin(),
            ]));
        }
    }
    let idx = |i: usize, j: usize| ((j % nv) * nu + (i % nu)) as u32;
    let mut indices = Vec::with_capacity(nu * nv * 6);
    for j in 0..nv {
        for i in 0..nu {
            let (a, b, c, d) = (idx(i, j), idx(i + 1, j), idx(i + 1, j + 1), idx(i, j + 1));
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Explode a welded mesh into a soup: one vertex per corner, no sharing.
fn explode_to_soup(mesh: &MeshEditBuffers) -> MeshEditBuffers {
    let mut vertices = Vec::with_capacity(mesh.indices.len());
    let mut indices = Vec::with_capacity(mesh.indices.len());
    for &vi in &mesh.indices {
        indices.push(vertices.len() as u32);
        vertices.push(mesh.vertices[vi as usize]);
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Remove triangles whose centroid lies inside a hole ball, leaving curved rims.
fn punch_holes(mesh: &MeshEditBuffers, holes: &[(Vec3, f32)]) -> MeshEditBuffers {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let c = tri
            .iter()
            .map(|&i| Vec3::from_array(mesh.vertices[i as usize].position))
            .sum::<Vec3>()
            / 3.0;
        if holes.iter().any(|&(center, r)| (c - center).length() <= r) {
            continue;
        }
        for &i in tri {
            indices.push(vertices.len() as u32);
            vertices.push(mesh.vertices[i as usize]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

/// Count boundary half-edges; zero means watertight.
fn open_edge_count(mesh: &MeshEditBuffers) -> usize {
    let mut directed: HashSet<(u32, u32)> = HashSet::with_capacity(mesh.indices.len());
    for tri in mesh.indices.as_chunks::<3>().0 {
        for e in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            directed.insert(e);
        }
    }
    directed
        .iter()
        .filter(|&&(a, b)| !directed.contains(&(b, a)))
        .count()
}

/// Production Close Holes options.
fn close_holes_options() -> MeshEditOptions {
    MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    }
}

/// Point on the torus surface at parameters in turns.
fn torus_point(big_r: f32, small_r: f32, u_turn: f32, v_turn: f32) -> Vec3 {
    let (u, v) = (
        u_turn * std::f32::consts::TAU,
        v_turn * std::f32::consts::TAU,
    );
    let ring = big_r + small_r * v.cos();
    Vec3::new(ring * u.cos(), ring * u.sin(), small_r * v.sin())
}

/// A soup STL reports accurate counts and closes curved rims watertight.
#[test]
fn soup_close_holes_reports_accurate_counts_and_closes_curved_rims() {
    let (big_r, small_r) = (10.0_f32, 3.0_f32);
    let welded = torus(96, 48, big_r, small_r);
    let soup = explode_to_soup(&welded);
    // Holes on curved parts: inner wall, top shoulder, outer equator.
    let holes = [
        (torus_point(big_r, small_r, 0.10, 0.50), 1.6_f32),
        (torus_point(big_r, small_r, 0.55, 0.25), 1.6),
        (torus_point(big_r, small_r, 0.80, 0.00), 1.6),
    ];
    let punched = punch_holes(&soup, &holes);
    assert!(
        open_edge_count(&punched) > 0,
        "punching must open real boundary loops"
    );
    let input_triangles = punched.triangle_count();

    let closed = fill_holes(&punched, None, close_holes_options()).expect("close holes");

    // Soup duplicates are not cut-line damage.
    assert_eq!(
        closed.report.healed_rims, 0,
        "soup duplicates must never be counted as healed nicks"
    );
    assert_eq!(
        closed.report.skipped_damaged_rims, 0,
        "simple curved rims must not be refused as damaged"
    );
    assert!(
        closed.report.filled_holes >= holes.len(),
        "every punched hole must close (got {})",
        closed.report.filled_holes
    );
    assert!(
        closed.report.output_triangles >= input_triangles,
        "the body must survive and gain caps, not be deleted (out {}, in {})",
        closed.report.output_triangles,
        input_triangles
    );
    assert_eq!(
        open_edge_count(&closed.mesh),
        0,
        "the closed soup solid must be watertight"
    );
}

/// Welding soup recovers shared vertices and is idempotent.
#[test]
fn soup_weld_recovers_topology_and_is_idempotent() {
    let welded = torus(40, 20, 10.0, 3.0);
    let soup = explode_to_soup(&welded);
    assert_eq!(soup.vertices.len(), soup.indices.len());

    let recovered = weld_soup_topology(&soup)
        .expect("weld ok")
        .expect("soup must weld");
    // Selection indices stay valid.
    assert_eq!(recovered.indices.len(), soup.indices.len());
    let distinct: HashSet<u32> = recovered.indices.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        welded.vertices.len(),
        "welding soup recovers exactly the shared vertices"
    );
    assert_eq!(open_edge_count(&recovered), 0, "the torus re-closes");

    assert!(
        weld_soup_topology(&welded).expect("weld ok").is_none(),
        "a welded mesh must pass through unchanged (no double-weld)"
    );
    let recompacted = crate::delete_crop::crop_to_selected_faces(
        &recovered,
        &crate::FaceSelection::new(vec![true; recovered.triangle_count()]),
        MeshEditOptions {
            compact_vertices: true,
            ..MeshEditOptions::default()
        },
    )
    .expect("compact")
    .mesh;
    assert!(
        weld_soup_topology(&recompacted).expect("weld ok").is_none(),
        "a compacted welded mesh must not weld again"
    );
}

/// Close Holes on soup is deterministic.
#[test]
fn soup_close_holes_is_deterministic() {
    let (big_r, small_r) = (10.0_f32, 3.0_f32);
    let soup = explode_to_soup(&torus(72, 36, big_r, small_r));
    let holes = [
        (torus_point(big_r, small_r, 0.20, 0.50), 1.7_f32),
        (torus_point(big_r, small_r, 0.65, 0.10), 1.7),
    ];
    let punched = punch_holes(&soup, &holes);
    let a = fill_holes(&punched, None, close_holes_options()).expect("close a");
    let b = fill_holes(&punched, None, close_holes_options()).expect("close b");
    assert_eq!(a.mesh.vertices, b.mesh.vertices);
    assert_eq!(a.mesh.indices, b.mesh.indices);
    assert_eq!(a.report, b.report);
}

/// The mm-perimeter path welds the soup first and closes small curved holes.
#[test]
fn soup_close_holes_with_mm_limit_closes_small_curved_holes() {
    let (big_r, small_r) = (10.0_f32, 3.0_f32);
    let soup = explode_to_soup(&torus(96, 48, big_r, small_r));
    let holes = [(torus_point(big_r, small_r, 0.33, 0.5), 1.5_f32)];
    let punched = punch_holes(&soup, &holes);

    let options = MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        max_rim_perimeter_mm: Some(30.0),
        ..MeshEditOptions::default()
    };
    let closed = fill_holes(&punched, None, options).expect("close");
    assert_eq!(
        closed.report.healed_rims, 0,
        "no phantom nicks under mm path"
    );
    assert!(closed.report.filled_holes >= 1, "the small hole closes");
    assert_eq!(open_edge_count(&closed.mesh), 0, "watertight");
}

/// Faces whose centroid lies within `radius` of `center`.
fn select_faces_near(mesh: &MeshEditBuffers, center: Vec3, radius: f32) -> Vec<bool> {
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
            (c - center).length() <= radius
        })
        .collect()
}

/// A large hole across the inner wall closes through an explicit selection.
#[test]
fn soup_strongly_curved_inner_wall_socket_closes_with_selection() {
    let (big_r, small_r) = (8.0_f32, 2.5_f32);
    let soup = explode_to_soup(&torus(160, 80, big_r, small_r));
    // Wide cap over the inner wall's high-curvature crease.
    let center = torus_point(big_r, small_r, 0.30, 0.5);
    let punched = punch_holes(&soup, &[(center, 2.2_f32)]);
    assert!(open_edge_count(&punched) > 0, "the curved rim is open");

    let selection = crate::FaceSelection::new(select_faces_near(&punched, center, 3.4));
    let closed = fill_holes(&punched, Some(&selection), close_holes_options()).expect("close");
    assert_eq!(
        closed.report.skipped_damaged_rims, 0,
        "a simple curved rim must not be refused as damaged"
    );
    assert!(
        closed.report.filled_holes >= 1,
        "the strongly curved socket must close (got {})",
        closed.report.filled_holes
    );
    // A mark welds only the faces it reaches; judge the welded form.
    let welded = weld_soup_topology(&closed.mesh)
        .expect("weld")
        .unwrap_or(closed.mesh);
    assert_eq!(open_edge_count(&welded), 0, "watertight after close");
}

/// A color seam fuses during rim healing instead of growing membrane walls.
#[test]
fn color_seam_fuses_into_closed_topology_instead_of_growing_membranes() {
    let (nu, nv) = (48_usize, 24_usize);
    let (big_r, small_r) = (10.0_f32, 3.0_f32);
    let mut seamed = torus(nu, nv, big_r, small_r);
    // Duplicate the i == 0 meridian in red; positions stay bit-identical.
    let base_count = seamed.vertices.len();
    let mut duplicate_of = vec![u32::MAX; base_count];
    for j in 0..nv {
        let original = (j * nu) as u32;
        let mut red = seamed.vertices[original as usize];
        red.color = [220, 40, 40, 255];
        duplicate_of[original as usize] = (seamed.vertices.len()) as u32;
        seamed.vertices.push(red);
    }
    // The last column reaches i == 0 through the wrap; point it at the copies.
    let triangle_count = seamed.indices.len() / 3;
    for t in 0..triangle_count {
        // Two triangles per quad, j-major.
        if (t / 2) % nu != nu - 1 {
            continue;
        }
        for k in 0..3 {
            let v = seamed.indices[t * 3 + k] as usize;
            let dup = duplicate_of[v];
            if dup != u32::MAX {
                seamed.indices[t * 3 + k] = dup;
            }
        }
    }
    assert!(
        open_edge_count(&seamed) > 0,
        "the color seam must read as an index-space slit"
    );
    let punched = punch_holes(
        &seamed,
        &[(torus_point(big_r, small_r, 0.55, 0.25), 1.6_f32)],
    );
    let input_triangles = punched.triangle_count();

    let closed = fill_holes(&punched, None, close_holes_options()).expect("close holes");

    assert!(
        closed.report.filled_holes >= 1,
        "the real hole must close (got {})",
        closed.report.filled_holes
    );
    assert_eq!(
        open_edge_count(&closed.mesh),
        0,
        "seam and hole both end closed — watertight output"
    );
    // A walled seam would add about 2*nv triangles along the meridian.
    let added = closed
        .report
        .output_triangles
        .saturating_sub(input_triangles);
    assert!(
        added < nv,
        "seam must fuse, not grow membrane walls (added {added} triangles)"
    );
}
