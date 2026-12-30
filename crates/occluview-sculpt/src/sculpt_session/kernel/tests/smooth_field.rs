//! Smooth height-field boundary, flatness, and byte-determinism tests.

use super::fixtures::*;
use super::smooth_relax::smooth_dab_at;
use super::smooth_shape::sheared_sheet_session;
use crate::sculpt_session::kernel::*;

#[test]
fn smooth_leaves_a_flat_patch_fixed_and_holds_the_open_boundary() {
    let mut flat = grid_session(6, 0.25, 0.0);
    flat.start_stroke();
    flat.set_remesh_armed(false);
    let flat_before = flat.verts.clone();
    for _ in 0..12 {
        let _ = flat.dab(&centered_dab(1.2, BrushMode::Smooth, 1.0));
    }
    assert_eq!(flat.verts, flat_before, "a flat patch must not move");

    let mut sheet = grid_session(8, 0.25, 0.5);
    let group = sheet.topology.group_of(grid_vertex(8, 0, 0));
    let boundary: Vec<(u32, DVec3)> = (0..sheet.topology.group_count() as u32)
        .filter(|&candidate| sheet.group_is_boundary(candidate))
        .map(|candidate| (candidate, sheet.group_v(candidate)))
        .collect();
    assert!(!boundary.is_empty(), "fixture must have an open boundary");
    sheet.start_stroke();
    sheet.set_remesh_armed(false);
    for _ in 0..20 {
        let _ = sheet.dab(&smooth_dab_at(sheet.group_v(group), 1.5, 1.0));
    }
    for (candidate, position) in boundary {
        assert_eq!(sheet.group_v(candidate), position, "boundary group moved");
    }
    assert!(
        sheet.group_v(group).z.abs() < 0.375,
        "the spike did not smooth under the held boundary"
    );
}

#[test]
fn smooth_same_dabs_give_the_same_bytes() {
    fn run() -> (Vec<u32>, Vec<u32>, Vec<u32>) {
        let mut session = sheared_sheet_session(1.5);
        let group = session.topology.group_of(grid_vertex(14, 0, 0));
        session.start_stroke();
        session.set_remesh_armed(false);
        for _ in 0..8 {
            let _ = session.dab(&smooth_dab_at(session.group_v(group), 1.8, 0.8));
        }
        (
            session.verts.iter().map(|value| value.to_bits()).collect(),
            session
                .normals()
                .iter()
                .map(|value| value.to_bits())
                .collect(),
            session.faces().to_vec(),
        )
    }
    assert_eq!(
        run(),
        run(),
        "identical Smooth dabs must give identical bytes"
    );
}
