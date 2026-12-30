#![allow(clippy::expect_used, reason = "test bodies unwrap expected geometry")]
use ContourSide::{Left, Right};

use super::*;

#[test]
fn plane_contains_the_chord_and_centers_on_entry() {
    let entry = Vec3::new(1.0, 2.0, 3.0);
    let exit = Vec3::new(1.0, 2.0, 1.0);
    let pose = disc_pose_through_chord(entry, exit, 40.0).expect("pose");
    assert_eq!(pose.center, entry, "disc centers on the entry point");
    let chord = exit - entry;
    assert!(
        pose.plane_normal.dot(chord).abs() < 1.0e-5,
        "normal not perpendicular to the chord: {}",
        pose.plane_normal
    );
    assert!(pose.plane_normal.dot(entry - pose.center).abs() < 1.0e-5);
    assert!(pose.plane_normal.dot(exit - pose.center).abs() < 1.0e-5);
    assert!((pose.plane_normal.length() - 1.0).abs() < 1.0e-5);
}

#[test]
fn plane_from_chord_is_deterministic() {
    let entry = Vec3::new(-4.0, 0.5, 2.0);
    let exit = Vec3::new(-4.6, 0.5, 3.1);
    let a = disc_pose_through_chord(entry, exit, 30.0).expect("pose a");
    let b = disc_pose_through_chord(entry, exit, 30.0).expect("pose b");
    assert_eq!(a, b, "same inputs must give an identical pose");
}

#[test]
fn degenerate_and_non_finite_chords_plant_nothing() {
    let p = Vec3::new(2.0, 2.0, 2.0);
    assert!(
        disc_pose_through_chord(p, p, 40.0).is_none(),
        "entry == exit"
    );
    assert!(
        disc_pose_through_chord(p, Vec3::NAN, 40.0).is_none(),
        "NaN exit"
    );
    assert!(
        disc_pose_through_chord(Vec3::new(f32::INFINITY, 0.0, 0.0), p, 40.0).is_none(),
        "non-finite entry"
    );
    for scale_hint in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            disc_pose_through_chord(p, Vec3::new(2.0, 2.0, 4.0), scale_hint).is_none(),
            "non-finite scale hint {scale_hint}"
        );
    }
}

#[test]
fn radius_tracks_thickness_and_is_capped_by_scale() {
    let thin = disc_pose_through_chord(Vec3::ZERO, Vec3::new(0.0, 0.0, 2.0), 100.0).expect("pose");
    assert!((thin.radius_mm - 8.0).abs() < 1.0e-4, "2mm*4 = 8mm radius");
    let capped = disc_pose_through_chord(Vec3::ZERO, Vec3::new(0.0, 0.0, 5.0), 6.0).expect("pose");
    assert!(capped.radius_mm <= 3.0 + 1.0e-4, "scale_hint*0.5 caps it");
    assert!(capped.radius_mm >= MIN_DISC_RADIUS_MM);
}

/// One layer of open edges `(a, b, side the material is on)`.
fn open_layer(edges: &[(Vec2, Vec2, ContourSide)]) -> Outline {
    Outline {
        edges: edges
            .iter()
            .map(|&(a, b, side)| Edge {
                a,
                b,
                material: Some(side),
            })
            .collect(),
        closed: false,
    }
}

fn parallel_walls() -> Outline {
    open_layer(&[
        (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Left),
        (Vec2::new(0.0, 2.0), Vec2::new(10.0, 2.0), Right),
    ])
}

#[test]
fn parallel_walls_measure_the_gap_across_the_normal() {
    let probe = wall_thickness_2d(Vec2::new(5.0, -0.3), &[parallel_walls()]).expect("probe");
    assert!((probe.entry - Vec2::new(5.0, 0.0)).length() < 1.0e-4);
    assert!((probe.exit - Vec2::new(5.0, 2.0)).length() < 1.0e-4);
    assert!(
        (probe.thickness_mm - 2.0).abs() < 1.0e-4,
        "{}",
        probe.thickness_mm
    );
}

fn l_with_far_wall() -> Outline {
    open_layer(&[
        (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Left),
        (Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0), Left),
        (Vec2::new(0.0, 6.0), Vec2::new(10.0, 6.0), Right),
    ])
}

#[test]
fn in_slice_probe_picks_the_true_nearest_opposite_segment() {
    let probe = wall_thickness_2d(Vec2::new(3.0, 0.1), &[l_with_far_wall()]).expect("probe");
    assert!((probe.entry - Vec2::new(3.0, 0.0)).length() < 1.0e-4);
    assert!(
        (probe.exit - Vec2::new(3.0, 6.0)).length() < 1.0e-4,
        "exit must be the exact intersection on the far wall, got {}",
        probe.exit
    );
    assert!((probe.thickness_mm - 6.0).abs() < 1.0e-4);
}

#[test]
fn open_edge_with_no_opposite_wall_reads_nothing() {
    let lone = [open_layer(&[(
        Vec2::new(0.0, 0.0),
        Vec2::new(10.0, 0.0),
        Left,
    )])];
    assert!(wall_thickness_2d(Vec2::new(5.0, 0.2), &lone).is_none());
}

#[test]
fn empty_contour_is_a_no_op() {
    assert!(wall_thickness_2d(Vec2::ZERO, &[]).is_none());
}

/// One layer of open two-point contours `(a, b, side the material is on)`.
fn open_section(lines: &[([f64; 3], [f64; 3], ContourSide)]) -> SceneSection {
    let mut scene = occluview_core::Scene::new();
    let mesh = occluview_core::Mesh::new(
        None,
        [Vec3::ZERO, Vec3::X, Vec3::Y]
            .map(occluview_core::Vertex::at)
            .to_vec(),
        vec![0, 1, 2],
    )
    .expect("triangle");
    scene.add(occluview_core::SceneMesh::new(mesh));
    SceneSection {
        per_layer: vec![LayerSection {
            layer_id: scene.meshes()[0].id(),
            polylines: lines
                .iter()
                .map(|&(a, b, side)| occluview_mesh_edit::SectionPolyline {
                    points: vec![DVec3::from_array(a), DVec3::from_array(b)],
                    closed: false,
                    material: Some(side),
                })
                .collect(),
        }],
    }
}

#[test]
fn world_probe_round_trips_through_the_plane_basis() {
    let normal = Vec3::Z;
    let section = open_section(&[
        ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], Left),
        ([0.0, 2.0, 0.0], [10.0, 2.0, 0.0], Right),
    ]);
    let click = Vec3::new(5.0, -0.3, 0.0);
    let probe = slice_wall_thickness(click, normal, &section).expect("probe");
    assert!(
        (probe.thickness_mm - 2.0).abs() < 1.0e-3,
        "{}",
        probe.thickness_mm
    );
    assert!(probe.entry.z.abs() < 1.0e-4 && probe.exit.z.abs() < 1.0e-4);
    assert!(probe.entry.distance(Vec3::new(5.0, 0.0, 0.0)) < 1.0e-3);
    assert!(probe.exit.distance(Vec3::new(5.0, 2.0, 0.0)) < 1.0e-3);
}

#[test]
fn non_finite_plane_inputs_plant_no_point_or_wall_reading() {
    let p = Vec3::new(2.0, 2.0, 2.0);
    let chord = disc_pose_through_chord(p, Vec3::new(2.0, 2.0, 4.0), 40.0);
    assert!(chord.is_some());

    let section = open_section(&[([0.0, 0.0, 0.0], [4.0, 0.0, 0.0], Left)]);
    assert!(slice_wall_thickness(Vec3::ZERO, Vec3::NAN, &section).is_none());
    assert!(slice_wall_thickness(Vec3::ZERO, Vec3::ZERO, &section).is_none());
    assert!(
        slice_wall_thickness(
            Vec3::ZERO,
            Vec3::Z,
            &open_section(&[
                ([f64::NAN; 3], [0.0; 3], Left),
                ([0.0; 3], [f64::NAN; 3], Left)
            ])
        )
        .is_none()
    );
}

#[test]
fn a_degenerate_segment_cannot_hide_the_opposite_wall() {
    let walls = [open_layer(&[
        (Vec2::new(5.0, 0.0), Vec2::new(5.0, 0.0), Left),
        (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Left),
        (Vec2::new(0.0, 2.0), Vec2::new(10.0, 2.0), Right),
    ])];
    let probe = wall_thickness_2d(Vec2::new(5.0, 0.0), &walls).expect("probe");
    assert!((probe.thickness_mm - 2.0).abs() < 1.0e-4);
    assert!((probe.exit - Vec2::new(5.0, 2.0)).length() < 1.0e-4);
}
