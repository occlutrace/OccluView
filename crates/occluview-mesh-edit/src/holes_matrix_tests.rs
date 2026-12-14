//! Fill-holes scenarios: default fill, pinch and shared rims, seams, pinholes,
//! attribute blending, and termination.

use crate::{EditVertex, MeshEditBuffers, MeshEditOptions, MeshTopology, fill_holes};
use glam::Vec3;
use std::collections::HashSet;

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

fn boundary_edge_count(indices: &[u32]) -> usize {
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
        .iter()
        .filter(|(a, b)| !directed.contains(&(*b, *a)))
        .count()
}

/// Square bowl (apex + 4-vertex rim) reused across pinch fixtures.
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

/// Shell with four interior holes, a border pinch, and an hourglass island.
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

    // Hole descriptors: ring, sector, and requested perimeter in mm.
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

    // Removing [a, c, b] of this cell leaves a hole touching the border at one vertex.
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
            // Outward winding for +Y-cap sphere rows.
            indices.extend_from_slice(&[a, d, c]);
            if !(ri == pinch_cell.0 && si == pinch_cell.1) {
                indices.extend_from_slice(&[a, c, b]);
            }
        }
    }

    // Self-crossing rim fanned from an apex: non-simple, must be refused.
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

    // Four punched holes, the border pinch, and one extra rim from a self-touching region.
    let interior_holes = hole_centers.len() + 2;
    (tri_mesh(vertices, indices), interior_holes)
}

#[test]
fn textured_scan_default_closes_all_interior_holes_and_protects_the_border() {
    let (mesh, interior_holes) = textured_scan_shell();
    let result = fill_holes(&mesh, None, MeshEditOptions::default()).expect("textured scan fill");

    // Every interior hole closes; the border and the hourglass stay open.
    assert_eq!(
        result.report.filled_holes, interior_holes,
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

    // Remaining boundary: the border plus the hourglass, and one zero-length crack.
    let sectors = 220;
    assert_eq!(
        positive_length_boundary_edges(&result.mesh),
        sectors + 4,
        "border stays open, hourglass stays open, nothing else"
    );
}

/// Boundary edges with nonzero length; zero-length junction cracks are tolerated.
fn positive_length_boundary_edges(mesh: &MeshEditBuffers) -> usize {
    let mut directed = HashSet::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        for edge in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            directed.insert(edge);
        }
    }
    directed
        .iter()
        .filter(|(a, b)| !directed.contains(&(*b, *a)))
        .filter(|(a, b)| mesh.vertices[*a as usize].position != mesh.vertices[*b as usize].position)
        .count()
}

#[test]
fn textured_scan_optional_mm_restraint_still_limits_large_holes() {
    let (mesh, _) = textured_scan_shell();
    let restrained = MeshEditOptions {
        max_rim_perimeter_mm: Some(15.0),
        ..MeshEditOptions::default()
    };
    let result = fill_holes(&mesh, None, restrained).expect("restrained fill");

    // The mm restraint holds back the two large holes and a corner fragment.
    assert_eq!(result.report.filled_holes, 3);
    assert_eq!(result.report.skipped_oversize_rims, 3);
    assert_eq!(result.report.skipped_border_rims, 1);
}

#[test]
fn three_fans_meeting_at_one_vertex_all_close() {
    // The junction splits into one vertex copy per fan.
    let mut vertices = vec![v([0.0, 0.0, 0.0])];
    let mut indices = Vec::new();
    for k in 0..3 {
        let angle = std::f32::consts::TAU * (k as f32) / 3.0;
        let (s, c) = angle.sin_cos();
        // Rim square anchored at the shared origin vertex, rotated per fan.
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

    let split = crate::pinch::split_boundary_pinch_vertices(&mesh, None).expect("pinch split");
    let (_, split_count) = split.expect("the shared vertex splits");
    assert_eq!(split_count, 1, "one junction vertex, split into three fans");

    let result = fill_holes(&mesh, None, guard_off()).expect("three-fan fill");
    assert_eq!(result.report.filled_holes, 3);
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
}

#[test]
fn two_holes_joined_through_a_shared_interior_edge_close_as_one() {
    // The shared edge is properly wound, so both openings form one 6-edge hole.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
}

#[test]
fn tiny_rims_of_three_four_and_five_edges_close_watertight() {
    // Tetrahedron missing one face.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);

    // Square bowl.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);

    // Pentagon fan from an apex.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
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
    // Duplicate rim vertex 1 and repoint one incident triangle to the copy.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
}

#[test]
fn rim_with_duplicate_position_but_distinct_indices_on_one_loop_still_closes() {
    // Two distinct indices with the same position must not weld or panic.
    let mut vertices = Vec::new();
    for i in 0..8 {
        let t = std::f32::consts::TAU * (i as f32) / 8.0;
        vertices.push(v([t.cos(), t.sin(), 0.1 * (2.0 * t).sin()]));
    }
    // Vertex 8 duplicates vertex 0 and joins the ring at the seam.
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
    assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
}

#[test]
fn fifty_pinholes_in_a_plane_all_close_while_the_border_stays() {
    // 40x40 mm grid with 50 single-triangle pinholes.
    let side = 40_usize;
    let mut vertices = Vec::new();
    for y in 0..=side {
        for x in 0..=side {
            vertices.push(v([x as f32, y as f32, 0.0]));
        }
    }
    let at = |x: usize, y: usize| (y * (side + 1) + x) as u32;
    let mut punched = 0_usize;
    let mut indices = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let (a, b, c, d) = (at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1));
            // Punch the lower triangle of every 5th interior cell along a diagonal.
            let interior = x > 1 && x < side - 2 && y > 1 && y < side - 2;
            let punch = interior && punched < 50 && x % 5 == 2 && y % 5 == 2;
            if punch {
                punched += 1;
            } else {
                indices.extend_from_slice(&[a, b, c]);
            }
            indices.extend_from_slice(&[a, c, d]);
        }
    }
    assert_eq!(punched, 50, "fixture must actually contain 50 pinholes");
    let mesh = tri_mesh(vertices, indices);

    let result = fill_holes(&mesh, None, MeshEditOptions::default()).expect("pinhole fill");
    assert_eq!(result.report.filled_holes, 50);
    assert_eq!(result.report.skipped_border_rims, 1, "plane border only");
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert_eq!(
        boundary_edge_count(&result.mesh.indices),
        4 * side,
        "only the outer border remains open"
    );
}

#[test]
fn two_tone_rim_colors_blend_into_the_cap() {
    let rim_len = 16_usize;
    let mut vertices: Vec<EditVertex> = (0..rim_len)
        .map(|index| {
            let t = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
            let mut vertex = v([t.cos(), t.sin(), 0.2 * (2.0 * t).sin()]);
            vertex.color = if index < rim_len / 2 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            };
            vertex
        })
        .collect();
    vertices.push(v([0.0, 0.0, -1.2]));
    let apex = rim_len as u32;
    let mut indices = Vec::new();
    for i in 0..rim_len as u32 {
        indices.extend_from_slice(&[apex, i, (i + 1) % rim_len as u32]);
    }
    let mesh = tri_mesh(vertices, indices);
    let input_vertices = mesh.vertices.len();

    let result = fill_holes(&mesh, None, guard_off()).expect("two-tone fill");
    assert_eq!(result.report.filled_holes, 1);
    let generated = &result.mesh.vertices[input_vertices..];
    assert!(!generated.is_empty(), "interpolated cap generates vertices");
    let mut saw_blend = false;
    for vertex in generated {
        let [r, _, b, a] = vertex.color;
        assert_eq!(a, 255);
        if r > 0 && b > 0 {
            saw_blend = true;
        }
    }
    assert!(
        saw_blend,
        "at least one cap vertex blends the two rim tones"
    );
}

#[test]
fn dense_zigzag_rim_terminates_quickly_and_reports_once() {
    // Thousands of tiny zigzag edges: every stage must stay bounded.
    let n = 3000_usize;
    let mut vertices = Vec::new();
    for i in 0..n {
        let t = std::f32::consts::TAU * (i as f32) / (n as f32);
        let r = 5.0 + if i % 2 == 0 { 0.0 } else { 0.008 };
        vertices.push(v([r * t.cos(), r * t.sin(), 0.002 * ((i % 3) as f32)]));
    }
    vertices.push(v([0.0, 0.0, -2.0]));
    let apex = n as u32;
    let mut indices = Vec::new();
    for i in 0..n as u32 {
        indices.extend_from_slice(&[apex, i, (i + 1) % n as u32]);
    }
    let mesh = tri_mesh(vertices, indices);

    let started = std::time::Instant::now();
    let result = fill_holes(&mesh, None, guard_off()).expect("zigzag fill terminates");
    let elapsed = started.elapsed();

    let filled = result.report.filled_holes;
    let skipped = result.report.warnings.len();
    assert_eq!(
        filled + skipped,
        1,
        "the rim either fills or warns, exactly once"
    );
    if filled == 1 {
        assert_eq!(boundary_edge_count(&result.mesh.indices), 0);
    }
    // Generous bound; it only guards against non-termination.
    assert!(
        elapsed.as_secs() < 60,
        "dense zigzag rim took {elapsed:?}: the fill path must stay bounded"
    );
}

/// Dome open at the top, closed by a fan at the bottom: one rim, which is a hole.
#[test]
fn the_sole_rim_of_a_closed_shell_is_a_hole_not_a_scan_border() {
    const RINGS: usize = 12;
    const SEGMENTS: usize = 24;
    let radius = 10.0_f32;

    let mut vertices = Vec::new();
    for ring in 0..RINGS {
        // Rim perimeter is over the half-diagonal threshold but still a hole.
        #[allow(clippy::cast_precision_loss)]
        let phi = std::f32::consts::FRAC_PI_6
            + (std::f32::consts::PI - std::f32::consts::FRAC_PI_6) * ring as f32 / RINGS as f32;
        for segment in 0..SEGMENTS {
            #[allow(clippy::cast_precision_loss)]
            let theta = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            vertices.push(v([
                radius * phi.sin() * theta.cos(),
                radius * phi.sin() * theta.sin(),
                radius * phi.cos(),
            ]));
        }
    }
    let apex = u32::try_from(vertices.len()).expect("index fits");
    vertices.push(v([0.0, 0.0, -radius]));

    let index = |ring: usize, segment: usize| -> u32 {
        u32::try_from(ring * SEGMENTS + segment % SEGMENTS).expect("index fits")
    };
    let mut indices = Vec::new();
    for ring in 0..RINGS - 1 {
        for segment in 0..SEGMENTS {
            let (a, b) = (index(ring, segment), index(ring, segment + 1));
            let (c, d) = (index(ring + 1, segment), index(ring + 1, segment + 1));
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    for segment in 0..SEGMENTS {
        let a = index(RINGS - 1, segment);
        let b = index(RINGS - 1, segment + 1);
        indices.extend_from_slice(&[a, apex, b]);
    }

    let mesh = tri_mesh(vertices, indices);
    assert!(
        boundary_edge_count(&mesh.indices) == SEGMENTS,
        "the fixture must have exactly one rim of {SEGMENTS} edges"
    );

    let filled = fill_holes(&mesh, None, MeshEditOptions::default()).expect("fill runs");

    assert_eq!(
        filled.report.skipped_border_rims, 0,
        "the sole rim of a closed shell is a hole, not the scan's outer border"
    );
    assert_eq!(filled.report.filled_holes, 1);
    assert_eq!(
        boundary_edge_count(&filled.mesh.indices),
        0,
        "the shell must come back watertight"
    );
}

/// Healing deletions appear in `removed_triangles`.
#[test]
fn healing_reports_the_triangles_it_actually_deleted() {
    // A small fan with one dangling needle hanging off its rim.
    let mesh = tri_mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([1.0, 0.0, 0.0]),
            v([0.5, 1.0, 0.0]),
            v([-0.5, 1.0, 0.0]),
            v([0.5, 2.0, 0.0]),
            v([0.5001, 2.0002, 0.0]),
        ],
        vec![0, 1, 2, 0, 2, 3, 3, 2, 4, 4, 2, 5],
    );
    let options = MeshEditOptions {
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    };

    let filled = fill_holes(&mesh, None, options).expect("fill runs");

    // If the mesh shrank, `removed_triangles` must explain it.
    let report = &filled.report;
    if report.output_triangles < report.input_triangles {
        assert!(
            report.removed_triangles > 0,
            "the mesh shrank from {} to {} triangles but the report says nothing was removed",
            report.input_triangles,
            report.output_triangles
        );
    }
    assert!(
        report.removed_triangles <= report.input_triangles,
        "cannot remove more triangles than went in"
    );
}

#[test]
fn refused_hole_with_a_floating_piece_counts_both_open_rims() {
    // A lone triangle whose cap would double its only face, plus a smaller
    // floating quad inside its box; every face is marked.
    let mesh = tri_mesh(
        vec![
            v([0.0, 0.0, 0.0]),
            v([10.0, 0.0, 0.0]),
            v([0.0, 10.0, 0.0]),
            v([1.0, 1.0, 0.0]),
            v([2.0, 1.0, 0.0]),
            v([2.0, 2.0, 0.0]),
            v([1.0, 2.0, 0.0]),
        ],
        vec![0, 1, 2, 3, 4, 5, 3, 5, 6],
    );
    let selection = crate::FaceSelection::new(vec![true; 3]);
    let result =
        crate::fill_selected_holes(&mesh, &selection, MeshEditOptions::default())
            .expect("a marked triangle and quad are valid");

    assert_eq!(result.report.filled_holes, 0, "neither rim can close");
    assert_eq!(
        result.report.skipped_damaged_rims, 2,
        "the refused hole and the piece's own open rim both count"
    );
    assert_eq!(
        result.report.warnings.len(),
        result.report.skipped_damaged_rims,
        "one warning per open rim"
    );
    assert_eq!(
        boundary_edge_count(&result.mesh.indices),
        7,
        "the triangle rim and the quad rim both stay open"
    );
}
