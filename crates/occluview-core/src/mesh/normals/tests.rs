//! Tests for vertex normal repair and duplicate-position smoothing.

use std::collections::HashMap;

use occluview_geometry::{DUPLICATE_NORMAL_DOT, MAX_PAIRWISE_DUPLICATE_GROUP};

use super::*;

#[test]
fn unusable_normals_without_a_smooth_normal_fall_back_to_z() {
    let mut vertices = vec![
        Vertex::at(Vec3::ZERO).with_normal(Vec3::X),
        Vertex::at(Vec3::X).with_normal(Vec3::new(f32::NAN, 0.0, 0.0)),
    ];
    repair_vertex_normals(&mut vertices, &[], 1.0);
    assert_eq!(vertices[0].normal, Vec3::X.to_array());
    assert_eq!(vertices[1].normal, Vec3::Z.to_array());
}

#[test]
fn a_crease_survives_a_group_past_the_pairwise_threshold() {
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

    smooth_duplicate_position_normals(&mut vertices, 1.0);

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
    let group = MAX_PAIRWISE_DUPLICATE_GROUP + 144;
    let mut vertices = Vec::with_capacity(group);
    for i in 0..group {
        let angle = i as f32 * 0.0005;
        let mut vertex = Vertex::at(Vec3::ZERO);
        vertex.normal = [angle.sin(), angle.cos(), 0.0];
        vertices.push(vertex);
    }

    smooth_duplicate_position_normals(&mut vertices, 1.0);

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

/// Deterministic LCG so parity tests need no `rand` dependency.
struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        // The 64-bit LCG constants from Knuth's MMIX.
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

/// `HashMap` grouping; reference for the sort-based path.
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
    // A small position pool guarantees duplicate groups of varying size.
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
    smooth_duplicate_position_normals(&mut actual, 1.0);

    assert_bitwise_equal_normals(&expected, &actual);
}

#[test]
fn sort_based_matches_brute_force_with_disagreeing_normals_across_threshold() {
    // Agreeing, disagreeing and near-duplicate positions in one group.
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
    smooth_duplicate_position_normals(&mut actual, 1.0);

    assert_bitwise_equal_normals(&expected, &actual);
}

#[test]
fn sort_based_matches_brute_force_on_empty_and_single_triangle() {
    let mut empty: Vec<Vertex> = Vec::new();
    let mut empty_expected: Vec<Vertex> = Vec::new();
    smooth_duplicate_position_normals(&mut empty, 1.0);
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
    smooth_duplicate_position_normals(&mut actual, 1.0);

    assert_bitwise_equal_normals(&expected, &actual);
}

/// A half-cylinder strip whose authored normals all point along +Z.
fn curved_strip(segments: usize) -> (Vec<Vertex>, Vec<u32>) {
    let step = std::f32::consts::PI / segments as f32;
    let mut vertices = Vec::with_capacity((segments + 1) * 2);
    for index in 0..=segments {
        let angle = step * index as f32;
        for y in [0.0, 1.0] {
            vertices.push(Vertex::at(Vec3::new(angle.cos(), y, angle.sin())).with_normal(Vec3::Z));
        }
    }
    let mut indices = Vec::with_capacity(segments * 6);
    for index in 0..segments {
        let base = u32::try_from(index * 2).expect("index fits u32");
        indices.extend_from_slice(&[base, base + 3, base + 2]);
        indices.extend_from_slice(&[base, base + 1, base + 3]);
    }
    (vertices, indices)
}

#[test]
fn a_flat_facet_field_on_a_curved_mesh_is_replaced_by_the_smoothed_normals() {
    let (mut vertices, indices) = curved_strip(60);
    assert!(
        vertices.len() > 100,
        "the flat-facet gate needs a large mesh"
    );

    repair_vertex_normals(&mut vertices, &indices, 1.0);

    let rim = Vec3::from_array(vertices[0].normal);
    assert!(
        rim.dot(Vec3::X) > 0.99,
        "the authored +Z normal at the rim must become the radial normal, got {rim:?}"
    );
    let apex = Vec3::from_array(vertices[60].normal);
    assert!(
        apex.dot(Vec3::Z) > 0.99,
        "the smoothed normal at the apex already pointed along +Z, got {apex:?}"
    );
}

/// Two facets half a millimeter apart, written in `unit` millimeters per file unit.
fn neighbouring_facets(unit: f32, normals: [Vec3; 2]) -> Vec<Vertex> {
    [
        ([0.0, 0.0, 0.0], 0),
        ([0.2, 0.0, 0.0], 0),
        ([0.0, 0.2, 0.0], 0),
        ([0.5, 0.0, 0.0], 1),
        ([0.7, 0.0, 0.0], 1),
        ([0.5, 0.0, 0.2], 1),
    ]
    .map(|(position, facet): ([f32; 3], usize)| {
        Vertex::at(Vec3::from_array(position) / unit).with_normal(normals[facet])
    })
    .to_vec()
}

#[test]
fn a_mesh_in_meters_keeps_the_normals_of_facets_half_a_millimeter_apart() {
    let authored = [Vec3::Z, Vec3::new(0.0, -1.0, 1.0).normalize()];
    for unit in [1.0, 1000.0] {
        let mut vertices = neighbouring_facets(unit, authored);
        repair_vertex_normals(&mut vertices, &[0, 1, 2, 3, 4, 5], unit);
        for (index, vertex) in vertices.iter().enumerate() {
            let got = Vec3::from_array(vertex.normal);
            assert!(
                got.dot(authored[index / 3]) > 0.999,
                "unit {unit}: vertex {index} came out at {got:?}"
            );
        }
    }
}

#[test]
fn a_mesh_in_meters_gets_smooth_normals_from_its_faces() {
    for unit in [1.0, 1000.0] {
        let mut vertices = neighbouring_facets(unit, [Vec3::ZERO; 2]);
        repair_vertex_normals(&mut vertices, &[0, 1, 2, 3, 4, 5], unit);
        for (index, vertex) in vertices.iter().enumerate() {
            let facet = [Vec3::Z, Vec3::NEG_Y][index / 3];
            let got = Vec3::from_array(vertex.normal);
            assert!(
                got.dot(facet) > 0.999,
                "unit {unit}: vertex {index} came out at {got:?}"
            );
        }
    }
}

/// Two facets whose first corners are 0.8 micrometers apart, under the 2 micrometer grouping step,
/// with normals 37 degrees apart, on a model smaller than one millimeter.
fn split_corner_pair(millimeters_per_unit: f32) -> (Vec<Vertex>, Vec<u32>) {
    let positions = [
        [0.0, 0.0, 0.0],
        [0.2, 0.0, 0.0],
        [0.0, 0.2, 0.0],
        [0.0008, 0.0, 0.0],
        [0.7, 0.0, 0.0],
        [0.0008, 0.4, -0.3],
    ];
    let vertices = positions
        .into_iter()
        .map(|position| Vertex::at(Vec3::from_array(position) / millimeters_per_unit))
        .collect();
    (vertices, (0..6).collect())
}

#[test]
fn a_model_under_a_millimeter_is_still_grouped_in_millimeters() {
    let (vertices, indices) = split_corner_pair(1.0);
    let mesh = crate::Mesh::new(None, vertices, indices).expect("two facets");

    // (0, 0, 1) and (0, 0.6, 0.8) sum to (0, 0.6, 1.8), along (0, 1, 3).
    let merged = Vec3::new(0.0, 1.0, 3.0).normalize();
    for index in [0, 3] {
        let normal = Vec3::from_array(mesh.vertices()[index].normal);
        assert!(
            (normal - merged).length() < 1e-4,
            "vertex {index}: {normal}"
        );
    }
}

#[test]
fn a_model_in_meters_gets_the_normals_of_the_same_model_in_millimeters() {
    let joined = Vec3::new(0.0, 1.0, 3.0).normalize();
    let (vertices, indices) = split_corner_pair(1000.0);
    let meters = crate::Mesh::new_in_unit(1000.0, None, vertices, indices).expect("facets");
    let confirmed = meters.in_millimeters(1000.0).expect("confirmed meters");
    let (vertices, indices) = split_corner_pair(1.0);
    let millimeters = crate::Mesh::new(None, vertices, indices).expect("facets");
    for (a, b) in confirmed.vertices().iter().zip(millimeters.vertices()) {
        let (a, b) = (Vec3::from_array(a.normal), Vec3::from_array(b.normal));
        assert!((a - b).length() < 1e-4, "{a} and {b}");
    }

    // A file declared in meters that holds millimeters is joined once that is confirmed.
    let (vertices, indices) = split_corner_pair(1.0);
    let declared = crate::Mesh::new_in_unit(1000.0, None, vertices, indices).expect("facets");
    let apart = Vec3::from_array(declared.vertices()[0].normal);
    assert!((apart - Vec3::Z).length() < 1e-4, "{apart}");
    let confirmed = declared.in_millimeters(1.0).expect("confirmed millimeters");
    let merged = Vec3::from_array(confirmed.vertices()[0].normal);
    assert!((merged - joined).length() < 1e-4, "{merged}");
}

#[test]
fn large_triangle_smooth_normal_stays_unit() {
    let side = 1.0e10_f32;
    let mut vertices = vec![
        Vertex::at(Vec3::ZERO),
        Vertex::at(Vec3::new(side, 0.0, 0.0)),
        Vertex::at(Vec3::new(0.0, 0.0, side)),
    ];

    repair_vertex_normals(&mut vertices, &[0, 1, 2], 1.0);

    for (index, vertex) in vertices.iter().enumerate() {
        let normal = Vec3::from_array(vertex.normal);
        assert!(
            (normal - Vec3::NEG_Y).length() < 1.0e-4,
            "vertex {index} should carry the facet normal -Y of the (b-a)x(c-a) \
             cross product at scale {side}, got {normal:?}"
        );
    }
}

#[test]
fn tiny_triangle_smooth_normal_keeps_direction() {
    let side = 1.0e-10_f32;
    let mut vertices = vec![
        Vertex::at(Vec3::ZERO),
        Vertex::at(Vec3::new(side, 0.0, 0.0)),
        Vertex::at(Vec3::new(0.0, 0.0, side)),
    ];

    repair_vertex_normals(&mut vertices, &[0, 1, 2], 1.0);

    for (index, vertex) in vertices.iter().enumerate() {
        let normal = Vec3::from_array(vertex.normal);
        assert!(
            (normal - Vec3::NEG_Y).length() < 1.0e-4,
            "vertex {index} should carry the facet normal -Y of the (b-a)x(c-a) \
             cross product at scale {side}, got {normal:?}"
        );
    }
}

#[test]
fn a_shared_position_split_by_a_batch_edge_averages_as_one() {
    let tilted = [Vec3::Z, Vec3::new(0.2, 0.0, 1.0), Vec3::new(0.0, 0.2, 1.0)];
    let mut whole: Vec<Vertex> = (0..9_u8)
        .map(|i| {
            Vertex::at(Vec3::X * f32::from(i / 3))
                .with_normal(tilted[usize::from(i % 3)].normalize())
        })
        .collect();
    let keyed: Vec<([i32; 3], u32)> = (0..9_u8)
        .map(|i| ([i32::from(i / 3), 0, 0], u32::from(i)))
        .collect();
    let mut batched = whole.clone();

    average_shared_positions(&mut whole, &keyed, keyed.len());
    average_shared_positions(&mut batched, &keyed, 2);

    for (a, b) in whole.iter().zip(&batched) {
        assert_eq!(a.normal.map(f32::to_bits), b.normal.map(f32::to_bits));
    }
    assert_eq!(whole[0].normal, whole[1].normal);
    assert_ne!(whole[0].normal, Vec3::Z.to_array());
}
