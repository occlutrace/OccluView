//! Sculpt sessions over a confirmed-meter layer must match a millimeter layer.
#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use std::time::{Duration, Instant};

use glam::Vec3;
use occluview_core::{Mesh, SourceUnit, UnitInterpretation, Vertex};

use super::*;

const HALF_CELLS: usize = 8;
const SIDE: usize = HALF_CELLS * 2 + 1;
const SPACING_MM: f32 = 0.5;
const THICKNESS_MM: f32 = 1.8;
const RADIUS_MM: f32 = 3.0;
const TOP_CENTER: usize = SIDE * SIDE + HALF_CELLS * SIDE + HALF_CELLS;

#[test]
fn confirmed_meters_sculpt_like_millimeters() {
    let mm_scene = scene_of(SceneMesh::new(slab_mesh(1.0)));
    let meter_scene = scene_of(confirmed_meter_entry());

    point_dabs_match_and_stop_at_wall(&mm_scene, &meter_scene);
    swept_ray_steps_match(&mm_scene, &meter_scene);
}

fn slab_mesh(millimeters_per_file_unit: f32) -> Mesh {
    let vertices = slab_vertices(millimeters_per_file_unit);
    let mut indices = Vec::new();
    append_slab_grid_faces(&mut indices);
    append_slab_side_faces(&mut indices);
    // The unit a glTF reader states, so positions are joined at the same physical distance.
    Mesh::new_in_unit(
        millimeters_per_file_unit,
        Some("slab".to_string()),
        vertices,
        indices,
    )
    .expect("valid slab fixture")
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Fixture coordinates are small exact integers."
)]
fn slab_vertices(millimeters_per_file_unit: f32) -> Vec<Vertex> {
    let mut vertices = Vec::with_capacity(2 * SIDE * SIDE);
    for layer in 0..2 {
        let z = if layer == 0 { -THICKNESS_MM } else { 0.0 };
        for y in 0..SIDE {
            for x in 0..SIDE {
                let px = (x as f32 - HALF_CELLS as f32) * SPACING_MM;
                let py = (y as f32 - HALF_CELLS as f32) * SPACING_MM;
                vertices.push(Vertex::at(Vec3::new(px, py, z) / millimeters_per_file_unit));
            }
        }
    }
    vertices
}

fn slab_index(layer: usize, x: usize, y: usize) -> u32 {
    u32::try_from(layer * SIDE * SIDE + y * SIDE + x).expect("slab index fits u32")
}

fn append_slab_grid_faces(indices: &mut Vec<u32>) {
    for y in 0..SIDE - 1 {
        for x in 0..SIDE - 1 {
            let (ba, bb, bc, bd) = (
                slab_index(0, x, y),
                slab_index(0, x + 1, y),
                slab_index(0, x, y + 1),
                slab_index(0, x + 1, y + 1),
            );
            let (ta, tb, tc, td) = (
                slab_index(1, x, y),
                slab_index(1, x + 1, y),
                slab_index(1, x, y + 1),
                slab_index(1, x + 1, y + 1),
            );
            indices.extend_from_slice(&[ta, tb, td, ta, td, tc]);
            indices.extend_from_slice(&[ba, bd, bb, ba, bc, bd]);
        }
    }
}

fn append_slab_side_faces(indices: &mut Vec<u32>) {
    fn push_quad(indices: &mut Vec<u32>, corners: [u32; 4]) {
        indices.extend_from_slice(&[
            corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
        ]);
    }
    for x in 0..SIDE - 1 {
        push_quad(
            indices,
            [
                slab_index(0, x, 0),
                slab_index(0, x + 1, 0),
                slab_index(1, x + 1, 0),
                slab_index(1, x, 0),
            ],
        );
        push_quad(
            indices,
            [
                slab_index(0, x + 1, SIDE - 1),
                slab_index(0, x, SIDE - 1),
                slab_index(1, x, SIDE - 1),
                slab_index(1, x + 1, SIDE - 1),
            ],
        );
    }
    for y in 0..SIDE - 1 {
        push_quad(
            indices,
            [
                slab_index(0, 0, y + 1),
                slab_index(0, 0, y),
                slab_index(1, 0, y),
                slab_index(1, 0, y + 1),
            ],
        );
        push_quad(
            indices,
            [
                slab_index(0, SIDE - 1, y),
                slab_index(0, SIDE - 1, y + 1),
                slab_index(1, SIDE - 1, y + 1),
                slab_index(1, SIDE - 1, y),
            ],
        );
    }
}

fn scene_of(entry: SceneMesh) -> Arc<Scene> {
    let mut scene = Scene::new();
    scene.add(entry);
    Arc::new(scene)
}

fn confirmed_meter_entry() -> SceneMesh {
    let mut entry =
        SceneMesh::new(slab_mesh(1000.0)).with_import_units(UnitInterpretation::ambiguous_gltf());
    assert!(
        entry.confirm_import_units(SourceUnit::Meters),
        "confirming meters must rewrite the layer in millimeters"
    );
    entry
}

fn prepared_session(scene: &Arc<Scene>) -> SculptSession {
    let mut tool = SculptTool::default();
    assert!(
        !tool.queue_preparation(Arc::clone(scene), 0),
        "a fresh preparation has not landed yet"
    );
    let pending = tool
        .pending_preparation
        .as_ref()
        .expect("preparation worker");
    let deadline = Instant::now() + Duration::from_secs(30);
    let result = pending
        .receiver
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .expect("preparation never landed");
    let pending = tool.pending_preparation.take().expect("preparation worker");
    drop(pending.thread.join());
    result.expect("the preparation worker succeeds")
}

fn positions(session: &SculptSession) -> Vec<[f32; 3]> {
    session
        .shadow
        .read()
        .expect("shadow lock")
        .iter()
        .map(|vertex| vertex.position)
        .collect()
}

fn assert_same_positions(mm: &SculptSession, meter: &SculptSession, context: &str) {
    let mm_positions = positions(mm);
    let meter_positions = positions(meter);
    // Both layers hold the same millimeter geometry and see the same dabs, so every
    // vertex count and coordinate matches bit for bit.
    assert_eq!(
        meter_positions.len(),
        mm_positions.len(),
        "{context}: vertex counts differ"
    );
    assert_eq!(meter_positions, mm_positions, "{context}: positions differ");
}

fn center_stroke() -> BrushStroke {
    BrushStroke {
        center: [0.0, 0.0, 0.0],
        radius_mm: RADIUS_MM,
        strength: 1.0,
        view_dir: [0.0, 0.0, -1.0],
    }
}

fn center_dab(session: &mut SculptSession, mode: BrushMode) -> DabOutcome {
    session.apply_dab(center_stroke(), mode)
}

fn point_dabs_match_and_stop_at_wall(mm_scene: &Arc<Scene>, meter_scene: &Arc<Scene>) {
    let mut mm = prepared_session(mm_scene);
    let mut meter = prepared_session(meter_scene);
    let mm_add = center_dab(&mut mm, BrushMode::Add);
    let meter_add = center_dab(&mut meter, BrushMode::Add);
    assert!(mm_add.failure.is_none() && meter_add.failure.is_none());
    assert_eq!(
        meter_add.touched, mm_add.touched,
        "Add moved different vertices"
    );
    assert_same_positions(&mm, &meter, "after Add");
    // One full dose has amplitude radius * 0.12 * strength = 3.0 * 0.12 * 1.0 = 0.36 mm;
    // the centre sits at weight 1 and autosmooth clamps its lift into (0, 0.36] mm.
    let depth_limit = f64::from(RADIUS_MM) * 0.12;
    let depth = f64::from(positions(&mm)[TOP_CENTER][2]);
    assert!(
        depth > 0.0 && depth <= depth_limit + 1e-6,
        "one full-dose Add must lift the centre into (0, {depth_limit}] mm, lifted {depth}"
    );

    for _ in 0..24 {
        let mm_remove = center_dab(&mut mm, BrushMode::Remove);
        let meter_remove = center_dab(&mut meter, BrushMode::Remove);
        assert!(mm_remove.failure.is_none() && meter_remove.failure.is_none());
        assert_eq!(
            meter_remove.touched, mm_remove.touched,
            "Remove moved different vertices"
        );
    }
    assert_same_positions(&mm, &meter, "after Remove");
    // A 1.8 mm wall with a 0.8 mm minimum leaves (1.8 - 0.8) / 2 = 0.5 mm per side,
    // so the top face stops at z = -0.5 mm; 0.03 mm is the kernel wall-guard tolerance.
    let wall_reserve = (f64::from(THICKNESS_MM) - 0.8) * 0.5;
    let stop = f64::from(positions(&mm)[TOP_CENTER][2]);
    assert!(
        (stop + wall_reserve).abs() < 0.03,
        "the top face must stop {wall_reserve} mm below its opening plane, ended at {stop}"
    );
}

fn sweep_step(x: f32, mode: BrushMode) -> BrushRayStep {
    BrushRayStep {
        origin: [x, 0.0, 5.0],
        direction: [0.0, 0.0, -1.0],
        near_mm: 0.0,
        far_mm: 10.0,
        clip_plane: None,
        radius_mm: RADIUS_MM,
        strength: 1.0,
        mode,
        tip: SculptTip::Ball,
        axis: None,
        hold: false,
        preserve_skirt: false,
        at_ms: 0.0,
    }
}

fn swept_ray_steps_match(mm_scene: &Arc<Scene>, meter_scene: &Arc<Scene>) {
    let mut mm = prepared_session(mm_scene);
    let mut meter = prepared_session(meter_scene);
    let cancel = AtomicBool::new(false);
    let mut last_touched = Vec::new();
    for x in [-1.0_f32, 1.0_f32] {
        let step = sweep_step(x, BrushMode::Add);
        let mm_outcome = mm
            .apply_ray_step_cancellable(&step, occluview_sculpt::DWELL_FULL_DOSE_MS, &cancel)
            .expect("uncancelled ray step");
        let meter_outcome = meter
            .apply_ray_step_cancellable(&step, occluview_sculpt::DWELL_FULL_DOSE_MS, &cancel)
            .expect("uncancelled ray step");
        assert!(mm_outcome.failure.is_none() && meter_outcome.failure.is_none());
        assert_eq!(
            meter_outcome.touched, mm_outcome.touched,
            "a swept ray step at x = {x} moved different vertices"
        );
        last_touched = mm_outcome.touched;
    }
    // Both steps cross the slab within the 3.0 mm radius, so they move vertices and
    // the second crossing point at x = 1.0 lifts the centre above its opening plane z = 0.
    assert!(
        !last_touched.is_empty(),
        "the swept ray step must move the surface"
    );
    assert_same_positions(&mm, &meter, "after the swept ray steps");
    assert!(
        positions(&mm)[TOP_CENTER][2] > 0.0,
        "the swept path crosses the centre and must lift it"
    );
}
