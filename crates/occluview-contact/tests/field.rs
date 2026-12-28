//! The measurement: sign, reach, determinism and cancellation. A gap is
//! positive, an interference negative, and repeated runs agree bit for bit.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::float_cmp,
    reason = "field tests unwrap fixtures and compare exact values"
)]

mod support;

use occluview_contact::{
    ContactSettings, NO_CONTACT_MM, SEARCH_RADIUS_MM, TIGHTNESS, compute_contact_field,
};
use support::{bits, field, field_cancelled, field_with, plate, quad};

#[test]
fn a_gap_reads_positive_and_an_interference_reads_negative() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));

    let below = plate((5.0, 5.0, 10, 10, -0.1, false));
    let gap = field(&subject, &below);
    assert_eq!(
        gap.diagnostics.subject_measured,
        u32::try_from(subject.vertex_count()).unwrap(),
        "every vertex has an opposing surface within a tenth of a millimetre"
    );
    for (vertex, value) in gap.subject_signed_mm.iter().enumerate() {
        assert!(
            (f64::from(*value) - 0.1).abs() < 1e-4,
            "vertex {vertex} reads {value}, not a 0.1 mm gap"
        );
        assert!(*value > 0.0, "a gap is positive");
    }

    let above = plate((5.0, 5.0, 10, 10, 0.1, false));
    let interference = field(&subject, &above);
    for (vertex, value) in interference.subject_signed_mm.iter().enumerate() {
        assert!(
            (f64::from(*value) + 0.1).abs() < 1e-4,
            "vertex {vertex} reads {value}, not a 0.1 mm interference"
        );
    }
    assert_eq!(
        interference.diagnostics.subject_penetrating,
        u32::try_from(subject.vertex_count()).unwrap(),
        "an interference is counted as penetration"
    );
}

#[test]
fn the_sign_follows_the_antagonists_winding() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let above = plate((5.0, 5.0, 10, 10, 0.1, false));
    let above_flipped = plate((5.0, 5.0, 10, 10, 0.1, true));

    let interference = field(&subject, &above);
    let gap = field(&subject, &above_flipped);
    for (vertex, value) in gap.subject_signed_mm.iter().enumerate() {
        assert!(
            (f64::from(*value) - 0.1).abs() < 1e-4,
            "a reversed antagonist normal turns the same overlap into a gap at vertex {vertex}: \
             {value} against {}",
            interference.subject_signed_mm[vertex]
        );
    }
}

#[test]
fn both_surfaces_are_measured_with_opposite_signs() {
    let subject = plate((5.0, 5.0, 10, 10, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.1, false));
    let measured = field(&subject, &antagonist);

    assert_eq!(
        measured.diagnostics.subject_measured,
        u32::try_from(subject.vertex_count()).unwrap()
    );
    assert_eq!(
        measured.diagnostics.antagonist_measured,
        u32::try_from(antagonist.vertex_count()).unwrap()
    );
    assert!(
        measured
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 0.1).abs() < 1e-4)
    );
    assert!(
        measured
            .antagonist_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.1).abs() < 1e-4)
    );
    assert_eq!(measured.diagnostics.subject_penetrating, 0);
    assert_eq!(
        measured.diagnostics.antagonist_penetrating,
        u32::try_from(antagonist.vertex_count()).unwrap()
    );
}

#[test]
fn a_vertex_with_no_opposing_surface_is_not_measured() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let far = plate((5.0, 5.0, 10, 10, -5.0, false));
    let measured = field(&subject, &far);

    for value in &measured.subject_signed_mm {
        assert_eq!(*value, NO_CONTACT_MM, "five millimetres is out of reach");
    }
    assert_eq!(measured.diagnostics.subject_measured, 0);
    assert_eq!(measured.stats.contact_area_mm2, 0.0);
    assert_eq!(measured.stats.contacts, 0);
}

#[test]
fn deep_penetration_is_measured_instead_of_vanishing() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let spike = quad((-0.2, 0.2, -0.2, 0.2, 0.45, false));
    let measured = field(&subject, &spike);

    let centre = measured
        .subject_signed_mm
        .iter()
        .enumerate()
        .find(|(vertex, _)| subject.vertex(*vertex)[0] == 0.0 && subject.vertex(*vertex)[1] == 0.0)
        .map(|(_, value)| *value)
        .expect("the grid holds a centre vertex");
    assert!(
        (f64::from(centre) + 0.45).abs() < 1e-3,
        "a 0.45 mm interference reads {centre}, so the mark has a hole in it"
    );
    assert!(
        measured.diagnostics.subject_penetrating >= 1,
        "the interference is counted"
    );

    let scale = occluview_contact::ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
    assert!(
        scale.is_painted(f64::from(centre)),
        "a saturated interference is inside the painted range"
    );
    assert_eq!(
        scale.color_at(f64::from(centre))[3],
        255,
        "and it is fully opaque, not a faint rim"
    );

    let beyond = quad((-0.2, 0.2, -0.2, 0.2, 0.7, false));
    let unmeasured = field(&subject, &beyond);
    assert!(
        unmeasured
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "beyond {SEARCH_RADIUS_MM} mm the probe finds nothing, which is the sentinel's job"
    );
}

#[test]
fn the_measurement_is_bit_identical_across_runs_and_thread_counts() {
    let subject = plate((2.0, 2.0, 6, 6, 0.0, false));
    let mut antagonist = plate((5.0, 5.0, 12, 12, 0.0, false));
    for vertex in antagonist.positions.as_chunks_mut::<3>().0 {
        vertex[2] = -0.1 - 0.02 * vertex[0];
    }

    let first = field(&subject, &antagonist);
    let second = field(&subject, &antagonist);
    assert_eq!(
        bits(&first.subject_signed_mm),
        bits(&second.subject_signed_mm),
        "two runs disagree"
    );
    assert_eq!(
        bits(&first.antagonist_signed_mm),
        bits(&second.antagonist_signed_mm)
    );

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("a one-thread pool");
    let single = pool.install(|| {
        compute_contact_field(
            subject.soup(),
            antagonist.soup(),
            ContactSettings::default(),
            &occluview_geometry::surface::CancelFlag::new(),
        )
    });
    assert_eq!(
        bits(&first.subject_signed_mm),
        bits(&single.subject_signed_mm),
        "one thread produced a different field from many"
    );
    assert_eq!(
        bits(&first.antagonist_signed_mm),
        bits(&single.antagonist_signed_mm)
    );
}

/// Per-call probe baseline: build the index, then call `nearest` once per vertex.
#[allow(
    clippy::cast_possible_truncation,
    reason = "test positions are small and narrow to f32"
)]
fn per_call_probe(subject: &support::Mesh, antagonist: &support::Mesh) -> Vec<f32> {
    let index = occluview_geometry::surface::SurfaceIndex::build(antagonist.soup()).expect("index");
    let penetration_eps = f64::from(0.001_f32);
    subject
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|position| {
            let point = glam::DVec3::new(
                f64::from(position[0]),
                f64::from(position[1]),
                f64::from(position[2]),
            );
            index
                .nearest(point, SEARCH_RADIUS_MM)
                .map_or(NO_CONTACT_MM, |hit| {
                    let delta = point - hit.point;
                    let signed = delta.dot(hit.pseudo_normal);
                    if signed < -penetration_eps {
                        return signed as f32;
                    }
                    let gap = delta.length();
                    if gap <= SEARCH_RADIUS_MM {
                        gap as f32
                    } else {
                        NO_CONTACT_MM
                    }
                })
        })
        .collect()
}

/// Wall-clock smoke: run deliberately, on a quiet machine. The per-vertex
/// baseline calls `nearest` once per vertex; the reused-scratch probe must
/// match it bit for bit and stay below the midpoint of the two measured times.
#[test]
#[ignore = "wall-clock smoke: run deliberately, on a quiet machine"]
fn contact_field_probe_reuses_one_scratch_per_worker() {
    let subject = plate((20.0, 20.0, 400, 400, 0.0, false));
    let mut antagonist = plate((25.0, 25.0, 400, 400, 0.0, false));
    for vertex in antagonist.positions.as_chunks_mut::<3>().0 {
        vertex[2] = -0.1 - 0.02 * vertex[0];
    }

    let baseline_started = std::time::Instant::now();
    let baseline_subject = per_call_probe(&subject, &antagonist);
    let baseline_antagonist = per_call_probe(&antagonist, &subject);
    let baseline_ms = baseline_started.elapsed().as_secs_f64() * 1000.0;

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("a one-thread pool");
    let measured = pool.install(|| {
        compute_contact_field(
            subject.soup(),
            antagonist.soup(),
            ContactSettings::default(),
            &occluview_geometry::surface::CancelFlag::new(),
        )
    });

    assert_eq!(
        bits(&measured.subject_signed_mm),
        bits(&baseline_subject),
        "the reused-scratch probe changed the subject field"
    );
    assert_eq!(
        bits(&measured.antagonist_signed_mm),
        bits(&baseline_antagonist),
        "the reused-scratch probe changed the antagonist field"
    );
    let ceiling_ms = baseline_ms.midpoint(measured.diagnostics.worker_ms);
    assert!(
        measured.diagnostics.worker_ms < ceiling_ms,
        "the reused-scratch probe took {:.1} ms, not below the {:.1} ms midpoint of the {:.1} ms per-call baseline",
        measured.diagnostics.worker_ms,
        ceiling_ms,
        baseline_ms
    );
}

#[test]
fn a_job_cancelled_before_start_measures_nothing() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.1, false));
    let cancelled = field_cancelled(&subject, &antagonist);

    assert_eq!(cancelled.subject_signed_mm.len(), subject.vertex_count());
    assert!(
        cancelled
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "a job cancelled before it started measured nothing"
    );
    assert_eq!(
        cancelled.antagonist_signed_mm.len(),
        antagonist.vertex_count()
    );
    assert!(
        cancelled
            .antagonist_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "a job cancelled before it started measured nothing on the antagonist"
    );
    assert_eq!(cancelled.diagnostics.subject_measured, 0);
    assert_eq!(cancelled.diagnostics.antagonist_measured, 0);
    assert_eq!(cancelled.stats, occluview_contact::ContactStats::default());
}

#[test]
fn a_subject_mask_removes_triangles_from_the_opposing_index_only() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.01, false));
    let mask = vec![1_u8; subject.vertex_count()];
    let masked = occluview_geometry::surface::Soup {
        positions: &subject.positions,
        indices: &subject.indices,
        mask: Some(&mask),
    };
    let measured = compute_contact_field(
        masked,
        antagonist.soup(),
        ContactSettings::default(),
        &occluview_geometry::surface::CancelFlag::new(),
    );

    assert_eq!(
        measured.diagnostics.subject_measured,
        u32::try_from(subject.vertex_count()).unwrap(),
        "the subject mask does not remove subject vertices from probing"
    );
    assert_eq!(measured.diagnostics.antagonist_measured, 0);
    assert!(
        measured
            .antagonist_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM)
    );
    assert!(measured.diagnostics.index_failed);
    assert!(
        measured.stats.contact_area_mm2 > 0.0,
        "the subject statistics ignore the mask"
    );
}

#[test]
fn the_flatten_toggle_does_not_move_a_measured_gap() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.1, false));
    let plain = field_with(&subject, &antagonist, ContactSettings::default());
    let flattened = field_with(
        &subject,
        &antagonist,
        ContactSettings {
            flatten_patches: true,
            ..ContactSettings::default()
        },
    );
    assert_eq!(
        bits(&plain.subject_signed_mm),
        bits(&flattened.subject_signed_mm),
        "a gap is not a patch to collapse"
    );
}

#[test]
fn the_search_radius_setting_gates_gaps_and_widens_the_reach() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let near = plate((5.0, 5.0, 10, 10, -0.1, false));

    let narrow = field_with(
        &subject,
        &near,
        ContactSettings {
            search_radius_mm: 0.05,
            ..ContactSettings::default()
        },
    );
    assert!(
        narrow
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "a 0.05 mm gate must not report a 0.1 mm gap"
    );

    let fallback = field_with(
        &subject,
        &near,
        ContactSettings {
            search_radius_mm: 0.0,
            ..ContactSettings::default()
        },
    );
    assert!(
        fallback
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 0.1).abs() < 1e-4),
        "a non-positive setting falls back to the default radius"
    );

    let far = plate((5.0, 5.0, 10, 10, -1.0, false));
    let default = field(&subject, &far);
    assert!(
        default
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "one millimetre is out of the default reach"
    );
    let wide = field_with(
        &subject,
        &far,
        ContactSettings {
            search_radius_mm: 1.5,
            ..ContactSettings::default()
        },
    );
    assert!(
        wide.subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) - 1.0).abs() < 1e-4),
        "a larger setting widens the search reach"
    );
}

#[test]
fn a_negative_or_nonfinite_search_radius_uses_the_default() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let antagonist = plate((5.0, 5.0, 10, 10, -0.1, false));
    for radius in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let measured = field_with(
            &subject,
            &antagonist,
            ContactSettings {
                search_radius_mm: radius,
                ..ContactSettings::default()
            },
        );
        assert!(
            measured
                .subject_signed_mm
                .iter()
                .all(|value| (f64::from(*value) - 0.1).abs() < 1e-4),
            "radius {radius} must fall back to the default"
        );
    }
}

#[test]
fn a_penetration_beyond_the_default_reach_is_unmeasured_until_the_setting_widens_it() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let above = plate((5.0, 5.0, 10, 10, 0.7, false));

    let default = field(&subject, &above);
    assert!(
        default
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "0.7 mm of penetration is out of the default {SEARCH_RADIUS_MM} mm reach"
    );

    let wide = field_with(
        &subject,
        &above,
        ContactSettings {
            search_radius_mm: 1.0,
            ..ContactSettings::default()
        },
    );
    assert!(
        wide.subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.7).abs() < 1e-4),
        "a 1.0 mm setting reaches the 0.7 mm penetration"
    );
    assert_eq!(
        wide.diagnostics.subject_penetrating,
        u32::try_from(subject.vertex_count()).unwrap(),
        "every vertex is counted as penetrating"
    );
}

#[test]
fn a_small_gap_gate_does_not_hide_deeper_penetration() {
    let subject = plate((2.0, 2.0, 4, 4, 0.0, false));
    let above = plate((5.0, 5.0, 10, 10, 0.1, false));
    let measured = field_with(
        &subject,
        &above,
        ContactSettings {
            search_radius_mm: 0.05,
            ..ContactSettings::default()
        },
    );

    assert!(
        measured
            .subject_signed_mm
            .iter()
            .all(|value| (f64::from(*value) + 0.1).abs() < 1e-4),
        "0.05 mm gate still searches penetration to {SEARCH_RADIUS_MM} mm"
    );
    assert_eq!(
        measured.diagnostics.subject_penetrating,
        u32::try_from(subject.vertex_count()).unwrap()
    );
}

/// Two faces of a 90 degree ridge share the edge A-B; one subject vertex sits inside
/// the solid, straight back from that edge.
#[test]
fn penetration_projects_onto_the_closest_feature_normal() {
    let antagonist = support::Mesh::new(
        &[
            [0.0, 0.0, 0.0], // A, shared by both faces
            [1.0, 0.0, 0.0], // B, shared by both faces
            [1.0, 1.0, 0.0], // z = 0 face, normal +z
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0], // y = 0 face, normal +y
            [1.0, 0.0, 1.0],
        ],
        &[0, 1, 2, 0, 2, 3, 0, 4, 5, 0, 5, 1],
    );
    let subject = support::Mesh::new(&[[0.5, -0.1, -0.1]], &[]);

    let measured = field(&subject, &antagonist);
    let value = measured.subject_signed_mm[0];

    // Hand calculation: the closest point on the ridge is (0.5, 0, 0) on the shared
    // edge A-B, so delta = (0, -0.1, -0.1). The closest feature is that edge, whose
    // pseudonormal is the normalized sum of the two face normals, (0, 1, 1) / sqrt(2).
    // delta . pseudonormal = (-0.1 - 0.1) / sqrt(2) = -0.1414213562 mm.
    // Projecting onto the winning triangle's face normal, (0, 0, 1), gives -0.1 mm.
    assert!(
        (f64::from(value) + 0.141_421_36).abs() < 1e-5,
        "a vertex inside a 90 degree ridge reads {value} mm, not the -0.1414 mm \
         normal-projected depth along the edge the vertex is closest to"
    );
}
