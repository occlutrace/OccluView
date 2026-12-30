//! Tests for minimum-weight cap triangulation and rim checks.

use std::collections::HashMap;

use super::*;

#[test]
fn minimum_weight_cap_refuses_a_zero_area_rim() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0, Vec3::X * 3.0];
    assert!(min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new()).is_none());
}

fn contains_triangle(triangles: &[[usize; 3]], wanted: [usize; 3]) -> bool {
    triangles.iter().any(|triangle| {
        let mut triple = *triangle;
        triple.sort_unstable();
        triple == wanted
    })
}

/// Hole rim with a spike at vertex 1; the other vertices lie in `z = 0`.
const SPIKED_RIM: [Vec3; 5] = [
    Vec3::new(0.0, 0.0, 0.0),
    Vec3::new(1.0, 0.2, 1.0),
    Vec3::new(2.0, 0.0, 0.0),
    Vec3::new(2.0, 10.0, 0.0),
    Vec3::new(0.0, 10.0, 0.0),
];

/// Scan around [`SPIKED_RIM`]: two spike faces and the sheet beyond.
fn spiked_rim_support() -> Vec<RimSupport> {
    let rim = SPIKED_RIM;
    let behind = Vec3::new(1.0, -1.0, 0.0);
    vec![
        RimSupport::across(rim[0], rim[1], behind),
        RimSupport::across(rim[1], rim[2], behind),
        RimSupport::across(rim[2], rim[3], Vec3::new(3.0, 5.0, 0.0)),
        RimSupport::across(rim[3], rim[4], Vec3::new(1.0, 11.0, 0.0)),
        RimSupport::across(rim[4], rim[0], Vec3::new(-1.0, 5.0, 0.0)),
    ]
}

/// The cover goes round the spike instead of lying back over it.
#[test]
fn the_cover_does_not_lie_back_over_a_spike_of_the_scan() {
    let area = |triangles: &[[usize; 3]]| -> f32 {
        triangles
            .iter()
            .map(|&[a, b, c]| {
                (SPIKED_RIM[b] - SPIKED_RIM[a])
                    .cross(SPIKED_RIM[c] - SPIKED_RIM[a])
                    .length()
                    * 0.5
            })
            .sum()
    };
    let cover = min_weight_triangulation_hierarchical(
        &SPIKED_RIM,
        &spiked_rim_support(),
        &TakenTriangles::new(),
    )
    .expect("a cover exists");
    assert_eq!(cover.len(), SPIKED_RIM.len() - 2);
    assert!(
        !contains_triangle(&cover, [0, 1, 2]),
        "the cover lies on the spike: {cover:?}"
    );
    let over_the_spike = [[0, 2, 1], [0, 3, 2], [0, 4, 3]];
    assert!(
        area(&over_the_spike) < area(&cover),
        "the fixture is one where lying on the spike is the smaller cover"
    );
}

#[test]
fn the_cover_goes_round_a_triangle_the_surface_already_has() {
    let free = min_weight_triangulation_hierarchical(&SPIKED_RIM, &[], &TakenTriangles::new())
        .expect("cover");
    let mut wanted = free[0];
    wanted.sort_unstable();

    let taken = TakenTriangles::from([wanted]);
    let round =
        min_weight_triangulation_hierarchical(&SPIKED_RIM, &[], &taken).expect("a cover exists");
    assert_eq!(round.len(), SPIKED_RIM.len() - 2);
    assert!(
        !contains_triangle(&round, wanted),
        "the cover reuses a taken triangle: {round:?}"
    );

    let taken = TakenTriangles::from([[0, 1, 2]]);
    assert!(min_weight_triangulation_hierarchical(&SPIKED_RIM[..3], &[], &taken).is_none());
}

#[test]
fn hierarchical_membrane_caps_a_large_rim_watertight() {
    let n = 600;
    let points: Vec<Vec3> = (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let r = 10.0 + 0.4 * (a * 7.0).sin();
            Vec3::new(r * a.cos(), r * a.sin(), 1.5 * (a * 5.0).cos())
        })
        .collect();

    let tris = min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new())
        .expect("large rim must triangulate");
    assert_eq!(tris.len(), n - 2, "a full fan has n - 2 triangles");

    let mut edge_use: HashMap<(usize, usize), i32> = HashMap::new();
    for t in &tris {
        assert!(t[0] < n && t[1] < n && t[2] < n);
        assert!(
            t[0] != t[1] && t[1] != t[2] && t[2] != t[0],
            "no degenerate"
        );
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edge_use.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    assert!(
        edge_use.values().all(|&c| c <= 2),
        "no interior edge may be shared by more than two cap triangles"
    );
    assert_eq!(
        edge_use.values().filter(|&&c| c == 1).count(),
        n,
        "exactly the rim edges stay on the boundary"
    );
}

#[test]
fn hierarchical_membrane_is_deterministic() {
    let n = 640;
    let points: Vec<Vec3> = (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            Vec3::new(10.0 * a.cos(), 10.0 * a.sin(), (a * 6.0).sin())
        })
        .collect();
    let a =
        min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new()).expect("cap a");
    let b =
        min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new()).expect("cap b");
    assert_eq!(a, b, "the membrane triangulation must be deterministic");
}

#[test]
fn audit_mesh_edit_072_3_large_concave_rim_cover_area_matches_rim() {
    let n = 513_usize;
    let points: Vec<Vec3> = (0..n)
        .map(|k| {
            let angle = std::f32::consts::TAU * k as f32 / n as f32;
            let radius = match k {
                9 | 11 => 11.0,
                10 => 0.1,
                _ => 10.0,
            };
            Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.0)
        })
        .collect();
    let triangles = min_weight_triangulation_hierarchical(&points, &[], &TakenTriangles::new())
        .expect("a simple planar rim has a cover");
    assert_eq!(triangles.len(), n - 2);

    let mut rim_area = 0.0_f64;
    for index in 0..n {
        let a = points[index].as_dvec3();
        let b = points[(index + 1) % n].as_dvec3();
        rim_area += a.x * b.y - b.x * a.y;
    }
    let rim_area = rim_area.abs() * 0.5;
    let cover_area: f64 = triangles
        .iter()
        .map(|&[a, b, c]| {
            let (pa, pb, pc) = (
                points[a].as_dvec3(),
                points[b].as_dvec3(),
                points[c].as_dvec3(),
            );
            (pb - pa).cross(pc - pa).length() * 0.5
        })
        .sum();
    assert!(
        (cover_area - rim_area).abs() < 0.01,
        "a planar simple rim cover must tile it once: cover {cover_area}, rim {rim_area}"
    );
}
