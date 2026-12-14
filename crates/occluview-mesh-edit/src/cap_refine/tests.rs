use std::collections::{HashMap, HashSet};

use super::*;

#[test]
fn spatial_refinement_densifies_a_coarse_membrane_and_stays_manifold() {
    let rim_len = 8usize;
    let radius = 5.0_f32;
    let rim: Vec<EditVertex> = (0..rim_len)
        .map(|index| {
            let theta = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
            EditVertex::at([
                radius * theta.cos(),
                radius * theta.sin(),
                0.4 * (2.0 * theta).sin(),
            ])
        })
        .collect();
    let membrane: Vec<[usize; 3]> = (1..rim_len - 1).map(|i| [0, i, i + 1]).collect();

    let cap = refine_cap(
        &rim,
        membrane,
        CapDomain::Space,
        &TakenTriangles::new(),
        GeneratedVertexPolicy::InterpolateBoundary,
    );

    assert!(
        !cap.generated.is_empty(),
        "a coarse fan over an 8-gon must densify"
    );
    assert!(
        cap.generated
            .iter()
            .all(|vertex| vertex.position.iter().all(|c| c.is_finite())),
        "generated positions stay finite"
    );

    let is_rim_edge = |u: usize, v: usize| {
        u < rim_len && v < rim_len && ((u + 1) % rim_len == v || (v + 1) % rim_len == u)
    };
    let mut incidence: HashMap<(usize, usize), usize> = HashMap::new();
    for &[a, b, c] in cap.triangles() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *incidence.entry((u.min(v), u.max(v))).or_default() += 1;
        }
    }
    for (&(u, v), &owners) in &incidence {
        let expected = if is_rim_edge(u, v) { 1 } else { 2 };
        assert_eq!(
            owners, expected,
            "edge ({u}, {v}): expected {expected} owners, got {owners}"
        );
    }

    let position = |index: usize| -> Vec3 {
        if index < rim_len {
            Vec3::from_array(rim[index].position)
        } else {
            Vec3::from_array(cap.generated[index - rim_len].position)
        }
    };
    for &[a, b, c] in cap.triangles() {
        let (pa, pb, pc) = (position(a), position(b), position(c));
        assert!(
            (pb - pa).cross(pc - pa).length() > 1e-9,
            "refinement left a degenerate cap triangle"
        );
    }
}

#[test]
fn levels_grow_from_the_rim_and_parents_precede_their_midpoints() {
    let rim_len = 24usize;
    let rim: Vec<EditVertex> = (0..rim_len)
        .map(|index| {
            let theta = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
            EditVertex::at([4.0 * theta.cos(), 4.0 * theta.sin(), 0.0])
        })
        .collect();
    let fan: Vec<[usize; 3]> = (1..rim_len - 1).map(|i| [0, i + 1, i]).collect();
    for domain in [CapDomain::Plane, CapDomain::Space] {
        let cap = refine_cap(
            &rim,
            fan.clone(),
            domain,
            &TakenTriangles::new(),
            GeneratedVertexPolicy::InterpolateBoundary,
        );
        assert_eq!(cap.levels[0].vertex_count, rim_len);
        assert!(cap.levels.len() > 1, "{domain:?}: a 24-gon must densify");
        assert_eq!(
            cap.levels.last().map(|level| level.vertex_count),
            Some(rim_len + cap.generated.len())
        );
        for pair in cap.levels.windows(2) {
            assert!(pair[0].vertex_count < pair[1].vertex_count);
        }
        for level in &cap.levels {
            assert!(level
                .triangles
                .iter()
                .flatten()
                .all(|&vertex| vertex < level.vertex_count));
        }
        let position = |index: usize| -> Vec3 {
            if index < rim_len {
                Vec3::from_array(rim[index].position)
            } else {
                Vec3::from_array(cap.generated[index - rim_len].position)
            }
        };
        for (offset, &[a, b]) in cap.parents.iter().enumerate() {
            let index = rim_len + offset;
            assert!(a < index && b < index);
            assert!(position(index).distance((position(a) + position(b)) * 0.5) < 1e-5);
        }
    }
}

#[test]
fn the_refined_cap_is_a_triangulated_disc_over_the_original_rim() {
    let rim_len = 12usize;
    let rim: Vec<EditVertex> = (0..rim_len)
        .map(|index| {
            let theta = std::f32::consts::TAU * (index as f32) / (rim_len as f32);
            EditVertex::at([3.0 * theta.cos(), 3.0 * theta.sin(), 0.0])
        })
        .collect();
    let fan: Vec<[usize; 3]> = (1..rim_len - 1).map(|i| [0, i, i + 1]).collect();
    for domain in [CapDomain::Plane, CapDomain::Space] {
        let cap = refine_cap(
            &rim,
            fan.clone(),
            domain,
            &TakenTriangles::new(),
            GeneratedVertexPolicy::InterpolateBoundary,
        );
        assert_eq!(
            cap.triangles().len(),
            rim_len + 2 * cap.generated.len() - 2,
            "{domain:?}: refinement did not leave a closed triangulated disc"
        );
        let mut edges: HashSet<(usize, usize)> = HashSet::new();
        for &[a, b, c] in cap.triangles() {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                edges.insert((u.min(v), u.max(v)));
            }
        }
        for index in 0..rim_len {
            let next = (index + 1) % rim_len;
            assert!(
                edges.contains(&(index.min(next), index.max(next))),
                "{domain:?}: rim edge {index} left the cap"
            );
        }
    }
}

#[test]
fn a_generated_midpoint_averages_the_color_and_uv_of_its_endpoints() {
    let mut lower = EditVertex::at([0.0, 0.0, 0.0]);
    lower.color = [10, 20, 30, 40];
    lower.uv = [0.25, 0.5];
    let mut upper = EditVertex::at([2.0, 0.0, 0.0]);
    upper.color = [30, 40, 50, 60];
    upper.uv = [0.75, 0.25];
    let midpoint = midpoint_vertex(
        Vec3::new(1.0, 0.0, 0.0),
        &[lower, upper],
        [0, 1],
        GeneratedVertexPolicy::InterpolateBoundary,
    );
    assert_eq!(midpoint.position, [1.0, 0.0, 0.0]);
    assert_eq!(midpoint.color, [20, 30, 40, 50]);
    assert_eq!(midpoint.uv, [0.5, 0.375]);
}
