//! Large-grid, blending and termination scenarios for hole filling.

use super::{guard_off, tri_mesh, v};
use crate::tests::open_edge_count;
use crate::{EditVertex, MeshEditError, MeshEditOptions, fill_holes};

#[test]
fn fifty_pinholes_in_a_plane_all_close_while_the_border_stays() {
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
            // Punch the lower triangle of cells spaced five apart.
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
        open_edge_count(&result.mesh),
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
        assert_eq!(open_edge_count(&result.mesh), 0);
    }
    // Generous wall-clock ceiling: it catches a very slow fill, not a hang (a hang
    // never reaches this assertion).
    assert!(
        elapsed.as_secs() < 60,
        "dense zigzag rim took {elapsed:?}: the fill path must stay bounded"
    );
}

#[test]
fn the_sole_rim_of_a_closed_shell_is_a_hole_not_a_scan_border() {
    const RINGS: usize = 12;
    const SEGMENTS: usize = 24;
    let radius = 10.0_f32;

    let mut vertices = Vec::new();
    for ring in 0..RINGS {
        // The sole rim faces the full bbox diagonal, not the half used with several rims.
        let phi = std::f32::consts::FRAC_PI_6
            + (std::f32::consts::PI - std::f32::consts::FRAC_PI_6) * ring as f32 / RINGS as f32;
        for segment in 0..SEGMENTS {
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
        open_edge_count(&mesh) == SEGMENTS,
        "the fixture must have exactly one rim of {SEGMENTS} edges"
    );

    let filled = fill_holes(&mesh, None, MeshEditOptions::default()).expect("fill runs");

    assert_eq!(
        filled.report.skipped_border_rims, 0,
        "the sole rim of a closed shell is a hole, not the scan's outer border"
    );
    assert_eq!(filled.report.filled_holes, 1);
    assert_eq!(
        open_edge_count(&filled.mesh),
        0,
        "the shell must come back watertight"
    );
}

#[test]
fn healing_reports_the_triangles_it_actually_deleted() {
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

    let report = &filled.report;
    assert_eq!(
        report.removed_triangles, 1,
        "the needle triangle is the only triangle removed"
    );
    assert_eq!(report.healed_rims, 1, "one rim was healed");
    assert_eq!(
        report.output_triangles,
        report.input_triangles - report.removed_triangles,
        "the output mesh drops exactly the reported triangles"
    );
}

#[test]
fn unwelded_soup_of_twenty_thousand_triangles_is_refused() {
    let triangles = 20_000_usize;
    let vertices: Vec<EditVertex> = (0..triangles * 3)
        .map(|index| v([index as f32, 0.0, 0.0]))
        .collect();
    let indices: Vec<u32> = (0..vertices.len() as u32).collect();
    let mesh = tri_mesh(vertices, indices);
    let result = fill_holes(&mesh, None, guard_off());
    assert!(matches!(result, Err(MeshEditError::InvalidOptions { .. })));
}
