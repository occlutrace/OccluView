    use super::*;
    use std::collections::HashMap;

    /// A folding rim's coarse fan densifies through 3D bisection and stays
    /// manifold.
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
        // A coarse fan membrane: one hub at rim vertex 0.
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

    /// Every level is the cap as one pass left it: its triangles name only the
    /// vertices that existed then, and each generated vertex sits midway
    /// between two earlier ones.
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
