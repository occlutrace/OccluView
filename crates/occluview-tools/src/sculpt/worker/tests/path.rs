//! Tests that a stroke has the same shape whether the worker keeps up with the pointer or not.
#![allow(
    clippy::cast_precision_loss,
    reason = "Test coordinates are made from small counts."
)]

use super::*;

const COLUMNS: u32 = 121;
const ROWS: u32 = 61;
const SPACING_MM: f32 = 0.05;
const RADIUS_MM: f32 = 0.75;

/// A flat sheet in the XY plane, centered, facing +Z.
fn sheet() -> Mesh {
    let at = |index: u32, count: u32| (index as f32 - (count - 1) as f32 * 0.5) * SPACING_MM;
    let vertices = (0..COLUMNS * ROWS)
        .map(|id| {
            Vertex::at(Vec3::new(
                at(id % COLUMNS, COLUMNS),
                at(id / COLUMNS, ROWS),
                0.0,
            ))
        })
        .collect();
    let indices = (0..ROWS - 1)
        .flat_map(|row| (0..COLUMNS - 1).map(move |column| row * COLUMNS + column))
        .flat_map(|a| [a, a + 1, a + COLUMNS, a + COLUMNS, a + 1, a + COLUMNS + 1])
        .collect();
    Mesh::new(Some("sheet".into()), vertices, indices).expect("sheet")
}

/// A fast stroke across the sheet: five reports 1.2 mm and 80 ms apart.
fn flick() -> Vec<BrushRayStep> {
    (0..5_u16)
        .map(|report| BrushRayStep {
            origin: [f32::from(report) * 1.2 - 2.4, 0.0, 5.0],
            direction: [0.0, 0.0, -1.0],
            near_mm: 0.0,
            far_mm: 10.0,
            clip_plane: None,
            radius_mm: RADIUS_MM,
            strength: 0.5,
            mode: BrushMode::Add,
            tip: SculptTip::Ball,
            axis: None,
            hold: false,
            preserve_skirt: false,
            at_ms: f64::from(report) * 80.0,
        })
        .collect()
}

/// The committed mesh of the flick, sent all at once or one report at a time.
fn stroke(all_at_once: bool) -> Arc<Mesh> {
    let mesh = sheet();
    let worker = SculptWorker::spawn_for_tests(session_for(&mesh));
    if all_at_once {
        worker.set_queue_paused_for_tests(true);
        assert!(worker.wait_until_paused_for_tests(Duration::from_secs(2)));
    }
    for step in flick() {
        assert!(worker.try_apply_ray_step(step));
        if !all_at_once {
            assert!(worker.wait_until_idle(Duration::from_secs(30)));
        }
    }
    assert!(worker.finish_stroke());
    if all_at_once {
        worker.set_queue_paused_for_tests(false);
    }
    worker
        .wait_take_completion(Duration::from_secs(30))
        .expect("the stroke completes")
        .mesh
}

fn bits(mesh: &Mesh) -> Vec<([u32; 3], [u32; 3])> {
    mesh.vertices()
        .iter()
        .map(|vertex| {
            (
                vertex.position.map(f32::to_bits),
                vertex.normal.map(f32::to_bits),
            )
        })
        .collect()
}

#[test]
fn a_backlogged_fast_stroke_has_the_shape_of_a_prompt_one_and_no_gaps() {
    let prompt = stroke(false);
    let backlogged = stroke(true);
    assert_eq!(bits(&prompt), bits(&backlogged));
    assert_eq!(prompt.indices(), backlogged.indices());

    // Every stretch of the path is raised, not only the places the pointer was reported at.
    // The ends, which fewer dabs cover, are left out.
    let heights: Vec<(f32, f32)> = (-20_i16..=20)
        .map(|tenth| {
            let x = f32::from(tenth) * 0.1;
            let height = prompt
                .vertices()
                .iter()
                .filter(|vertex| {
                    (vertex.position[0] - x).abs() <= 0.06 && vertex.position[1].abs() <= 0.06
                })
                .map(|vertex| vertex.position[2])
                .fold(0.0_f32, f32::max);
            (x, height)
        })
        .collect();
    let peak = heights.iter().map(|&(_, h)| h).fold(0.0_f32, f32::max);
    assert!(peak > 0.0, "the stroke raised nothing");
    for (x, height) in heights {
        assert!(height > peak * 0.4, "a gap at x = {x}: {height} of {peak}");
    }
}
