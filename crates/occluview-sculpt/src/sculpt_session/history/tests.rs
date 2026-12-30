use glam::DVec3;

use crate::{BrushMode, DWELL_FULL_DOSE_MS, Dab};

use super::*;

#[test]
fn malformed_position_history_is_refused_before_any_write() {
    for (indices, positions) in [
        (vec![0, 1], vec![0.0, 0.0, 1.0]),
        (vec![0, u32::MAX], vec![0.0, 0.0, 1.0, 0.0, 0.0, 2.0]),
        (vec![0], vec![f32::NAN, 0.0, 0.0]),
    ] {
        let mut session = SculptSession::new(
            vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            vec![0, 1, 2],
        )
        .expect("valid mesh fixture");
        let before = session.verts.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            session.restore_topo(&indices, &positions, false, &TopoJournal::default())
        }));
        assert!(outcome.is_ok(), "malformed position history must not panic");
        assert!(
            outcome.expect("no panic").is_none(),
            "malformed history must be refused"
        );
        assert_eq!(
            session.verts, before,
            "refusal must preserve the whole surface"
        );
        assert!(session.restore(&indices, &positions).is_none());
        assert_eq!(session.verts, before);
    }
}

fn history_grid() -> (Vec<f32>, Vec<u32>) {
    let side = 5usize;
    let spacing = 4.0f64;
    let mut verts = Vec::with_capacity(side * side * 3);
    for y in 0..side {
        for x in 0..side {
            verts.extend_from_slice(&[
                (((x as f64) - 2.0) * spacing) as f32,
                (((y as f64) - 2.0) * spacing) as f32,
                0.0,
            ]);
        }
    }
    let index = |x: usize, y: usize| (y * side + x) as u32;
    let mut tris = Vec::new();
    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let (a, b, c, d) = (
                index(x, y),
                index(x + 1, y),
                index(x, y + 1),
                index(x + 1, y + 1),
            );
            tris.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    (verts, tris)
}

#[test]
fn restore_topo_refuses_a_stale_position_only_stroke() {
    let (verts, tris) = history_grid();
    let mut session = SculptSession::new(verts, tris).expect("valid grid fixture");

    session.start_stroke();
    session.set_remesh_armed(false);
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let first = session.dab(&Dab {
        center: DVec3::ZERO,
        radius: 1.0,
        strength: 0.5,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Deposit,
    });
    assert!(!first.is_empty(), "the first dab must move vertices");
    let record = session.end_stroke();
    assert!(
        record.journal.is_empty(),
        "the first stroke must not record topology"
    );

    session.start_stroke();
    session.set_dab_elapsed_ms(DWELL_FULL_DOSE_MS);
    let second = session.dab(&Dab {
        center: DVec3::ZERO,
        radius: 12.0,
        strength: 0.1,
        view: DVec3::new(0.0, 0.0, -1.0),
        mode: BrushMode::Deposit,
    });
    assert!(!second.is_empty(), "the remeshing dab must move vertices");
    let remesh = session.end_stroke();
    assert!(
        !remesh.journal.is_empty(),
        "the second stroke must record topology"
    );
    assert!(
        session.topology_revision() > record.journal.next_revision,
        "the remeshing stroke must advance the topology revision"
    );
    assert!(
        session
            .restore_topo(&record.indices, &record.before, false, &record.journal)
            .is_none(),
        "a stale revision must be refused"
    );
}

#[test]
fn audit_sculpt_089_1_empty_journal_base_mismatch_is_refused() {
    let mut donor = SculptSession::new(
        vec![5.0, 0.0, 0.0, 6.0, 0.0, 0.0, 5.0, 1.0, 0.0, 6.0, 1.0, 0.0],
        vec![0, 1, 2, 1, 3, 2],
    )
    .expect("valid donor mesh fixture");
    donor.start_stroke();
    donor.write_group_position(0, DVec3::new(5.0, 0.0, 0.25));
    let record = donor.end_stroke();
    assert!(
        record.journal.is_empty(),
        "a position-only stroke records no topology edits"
    );

    let mut target = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid target mesh fixture");
    let before = target.verts.clone();
    let outcome = target.restore_topo(&record.indices, &record.before, false, &record.journal);
    assert!(
        outcome.is_none(),
        "a journal whose base vertex, triangle, and group counts differ must be refused"
    );
    assert_eq!(
        target.verts, before,
        "a refused restore must not move any vertex"
    );
}
