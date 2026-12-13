use super::*;
use std::collections::HashMap;

#[test]
fn a_crease_survives_a_group_past_the_pairwise_threshold() {
    // Two clusters ninety degrees apart at one position: averaging the whole
    // group would put the mean on the bisector, 45 degrees off each side.
    let group = MAX_PAIRWISE_DUPLICATE_GROUP + 144;
    let mut vertices = Vec::with_capacity(group);
    for i in 0..group {
        let mut vertex = Vertex::at(Vec3::ZERO);
        vertex.normal = if i % 2 == 0 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        vertices.push(vertex);
    }

    smooth_duplicate_position_normals(&mut vertices);

    for vertex in &vertices {
        let normal = Vec3::from_array(vertex.normal);
        assert!(
            normal.dot(Vec3::Y) > 0.99 || normal.dot(Vec3::X) > 0.99,
            "a member of the crease came out at {normal:?}: it should \
                 still point the way its own cluster does, not along the \
                 bisector"
        );
    }
    assert!(
        vertices
            .iter()
            .any(|vertex| Vec3::from_array(vertex.normal).dot(Vec3::Y) > 0.99),
        "one side of the crease disappeared"
    );
    assert!(
        vertices
            .iter()
            .any(|vertex| Vec3::from_array(vertex.normal).dot(Vec3::X) > 0.99),
        "the other side of the crease disappeared"
    );
}

#[test]
fn a_coherent_group_past_the_threshold_still_averages_to_one_normal() {
    // The counterweight: clustering must not stop a genuinely coherent
    // pile from being smoothed, which is what the bounded path is for.
    let group = MAX_PAIRWISE_DUPLICATE_GROUP + 144;
    let mut vertices = Vec::with_capacity(group);
    for i in 0..group {
        let angle = i as f32 * 0.0005;
        let mut vertex = Vertex::at(Vec3::ZERO);
        vertex.normal = [angle.sin(), angle.cos(), 0.0];
        vertices.push(vertex);
    }

    smooth_duplicate_position_normals(&mut vertices);

    let first = Vec3::from_array(vertices[0].normal);
    for vertex in &vertices {
        let normal = Vec3::from_array(vertex.normal);
        assert!(
            normal.dot(first) > 0.9999,
            "a coherent group should come out as one normal, got \
                 {normal:?} against {first:?}"
        );
    }
}

/// Deterministic LCG (not the `rand` crate) so parity tests are
/// reproducible without a dependency.
struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        // Numerical Recipes constants.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 32) as u32
    }

    fn next_f32(&mut self, lo: f32, hi: f32) -> f32 {
        let t = f32::from(u16::try_from(self.next_u32() >> 16).unwrap_or(u16::MAX))
            / f32::from(u16::MAX);
        lo + t * (hi - lo)
    }
}

/// HashMap grouping in vertex-index order; reference for the sort-based
/// path.
fn brute_force_smooth_duplicate_position_normals(vertices: &mut [Vertex]) {
    let mut groups: HashMap<[i32; 3], Vec<usize>> = HashMap::with_capacity(vertices.len());
    for (index, vertex) in vertices.iter().enumerate() {
        groups
            .entry(position_key(vertex.position))
            .or_default()
            .push(index);
    }

    let source_normals: Vec<Vec3> = vertices
        .iter()
        .map(|vertex| {
            let normal = Vec3::from_array(vertex.normal);
            if normal.is_finite() && normal.length_squared() > f32::EPSILON {
                normal.normalize()
            } else {
                Vec3::ZERO
            }
        })
        .collect();
    let mut smoothed = source_normals.clone();

    for indices in groups.values().filter(|indices| indices.len() > 1) {
        for &index in indices {
            let current = source_normals[index];
            if current.length_squared() <= f32::EPSILON {
                continue;
            }

            let mut normal = Vec3::ZERO;
            for &neighbor in indices {
                let candidate = source_normals[neighbor];
                if candidate.length_squared() > f32::EPSILON
                    && candidate.dot(current) >= DUPLICATE_NORMAL_DOT
                {
                    normal += candidate;
                }
            }

            if normal.length_squared() > f32::EPSILON {
                smoothed[index] = normal.normalize();
            }
        }
    }

    for (vertex, normal) in vertices.iter_mut().zip(smoothed) {
        if normal.length_squared() > f32::EPSILON {
            vertex.normal = normal.to_array();
        }
    }
}

fn assert_bitwise_equal_normals(a: &[Vertex], b: &[Vertex]) {
    assert_eq!(a.len(), b.len());
    for (va, vb) in a.iter().zip(b) {
        for i in 0..3 {
            assert_eq!(
                va.normal[i].to_bits(),
                vb.normal[i].to_bits(),
                "normal component {i} differs: {:?} vs {:?}",
                va.normal,
                vb.normal
            );
        }
    }
}

#[test]
fn sort_based_matches_brute_force_on_randomized_soup() {
    let mut rng = Lcg(0x1234_5678_9abc_def0);
    // A small pool of quantized positions reused across many vertices
    // guarantees plenty of duplicate-position groups of varying size.
    let pool: Vec<[f32; 3]> = (0..12)
        .map(|_| {
            [
                rng.next_f32(-2.0, 2.0),
                rng.next_f32(-2.0, 2.0),
                rng.next_f32(-2.0, 2.0),
            ]
        })
        .collect();

    let mut vertices: Vec<Vertex> = Vec::new();
    for _ in 0..500 {
        let pos = pool[(rng.next_u32() as usize) % pool.len()];
        let raw = Vec3::new(
            rng.next_f32(-1.0, 1.0),
            rng.next_f32(-1.0, 1.0),
            rng.next_f32(-1.0, 1.0),
        );
        let normal = if raw.length_squared() > f32::EPSILON {
            raw.normalize()
        } else {
            Vec3::Z
        };
        vertices.push(Vertex::at(Vec3::from_array(pos)).with_normal(normal));
    }

    let mut expected = vertices.clone();
    brute_force_smooth_duplicate_position_normals(&mut expected);
    let mut actual = vertices.clone();
    smooth_duplicate_position_normals(&mut actual);

    assert_bitwise_equal_normals(&expected, &actual);
}

#[test]
fn sort_based_matches_brute_force_with_disagreeing_normals_across_threshold() {
    // Same quantized position, four vertices: two normals that agree,
    // one that disagrees (dot near zero), and a near-duplicate position
    // within the quantization epsilon. This exercises both branches of the
    // dot-threshold check and the position tolerance.
    let base = Vec3::new(0.1, -0.2, 0.3);
    let agree_a = Vec3::new(0.0, 0.0, 1.0);
    let agree_b = Vec3::new(0.05, 0.0, 0.999).normalize();
    let disagree = Vec3::new(1.0, 0.0, 0.0);

    let vertices = vec![
        Vertex::at(base).with_normal(agree_a),
        Vertex::at(base).with_normal(agree_b),
        Vertex::at(base).with_normal(disagree),
        Vertex::at(base + Vec3::new(0.0007, -0.0004, 0.0002)).with_normal(agree_a),
    ];

    let mut expected = vertices.clone();
    brute_force_smooth_duplicate_position_normals(&mut expected);
    let mut actual = vertices.clone();
    smooth_duplicate_position_normals(&mut actual);

    assert_bitwise_equal_normals(&expected, &actual);
}

#[test]
fn sort_based_matches_brute_force_on_empty_and_single_triangle() {
    let mut empty: Vec<Vertex> = Vec::new();
    let mut empty_expected: Vec<Vertex> = Vec::new();
    smooth_duplicate_position_normals(&mut empty);
    brute_force_smooth_duplicate_position_normals(&mut empty_expected);
    assert_bitwise_equal_normals(&empty, &empty_expected);

    let vertices = vec![
        Vertex::at(Vec3::ZERO).with_normal(Vec3::Z),
        Vertex::at(Vec3::X).with_normal(Vec3::Z),
        Vertex::at(Vec3::Y).with_normal(Vec3::Z),
    ];
    let mut expected = vertices.clone();
    brute_force_smooth_duplicate_position_normals(&mut expected);
    let mut actual = vertices.clone();
    smooth_duplicate_position_normals(&mut actual);

    assert_bitwise_equal_normals(&expected, &actual);
}
