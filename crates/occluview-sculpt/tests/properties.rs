//! Property tests for finite sculpt brush output.

use glam::DVec3;
use occluview_sculpt::{BrushMode, DWELL_FULL_DOSE_MS, Dab, SculptSession};
use proptest::prelude::*;

const SIDE: u16 = 12;
const HALF: f32 = 6.0;
const SPACING_MM: f32 = 0.5;

fn grid() -> (Vec<f32>, Vec<u32>) {
    let mut verts = Vec::with_capacity(usize::from(SIDE * SIDE) * 3);
    for row in 0..SIDE {
        for column in 0..SIDE {
            verts.extend_from_slice(&[
                (f32::from(column) - HALF + 0.5) * SPACING_MM,
                (f32::from(row) - HALF + 0.5) * SPACING_MM,
                0.0,
            ]);
        }
    }
    let mut tris = Vec::with_capacity(usize::from(SIDE - 1) * usize::from(SIDE - 1) * 6);
    let index = |column: u16, row: u16| u32::from(row * SIDE + column);
    for row in 0..SIDE - 1 {
        for column in 0..SIDE - 1 {
            tris.extend_from_slice(&[
                index(column, row),
                index(column + 1, row),
                index(column + 1, row + 1),
                index(column, row),
                index(column + 1, row + 1),
                index(column, row + 1),
            ]);
        }
    }
    (verts, tris)
}

fn mode() -> impl Strategy<Value = BrushMode> {
    prop_oneof![
        Just(BrushMode::Deposit),
        Just(BrushMode::Erode),
        Just(BrushMode::Smooth),
        Just(BrushMode::Relax),
        Just(BrushMode::Flatten),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn a_random_finite_dab_keeps_the_surface_finite(
        center_x in -2.0f64..2.0,
        center_y in -2.0f64..2.0,
        radius in 0.15f64..2.5,
        strength in 0.01f64..1.0,
        view in prop::array::uniform3(-1.0f64..1.0),
        elapsed_ms in 0.0f64..240.0,
        mode in mode(),
    ) {
        let (verts, tris) = grid();
        let Ok(mut session) = SculptSession::new(verts, tris) else {
            return Ok(());
        };
        let view = DVec3::from_array(view);
        let view = if view.length() > 1e-6 {
            view.normalize()
        } else {
            -DVec3::Z
        };
        session.start_stroke();
        session.set_dab_elapsed_ms(elapsed_ms.min(DWELL_FULL_DOSE_MS));
        let moved = session.dab(&Dab {
            center: DVec3::new(center_x, center_y, 0.0),
            radius,
            strength,
            view,
            mode,
        });
        prop_assert!(session.verts.iter().all(|value| value.is_finite()));
        let vertex_count = session.vertex_count();
        let indices_in_range =
            moved.iter().all(|&vertex| {
                usize::try_from(vertex).is_ok_and(|index| index < vertex_count)
            });
        prop_assert!(indices_in_range);
        let _ = session.end_stroke();
    }
}
