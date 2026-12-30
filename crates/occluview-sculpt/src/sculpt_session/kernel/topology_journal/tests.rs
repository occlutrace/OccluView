use glam::DVec3;

use crate::sculpt_session::SculptSession;

#[test]
fn material_only_journal_restores_reference_points_on_undo_and_redo() {
    let mut session = SculptSession::new(
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2],
    )
    .expect("valid mesh fixture");
    session.start_stroke();
    let mut journal = std::mem::take(&mut session.topo_journal);
    session.set_group_material(&mut journal, 0, DVec3::new(0.25, 0.5, 0.75), None);
    session.topo_journal = journal;
    let record = session.end_stroke();
    assert!(!record.journal.is_empty());
    session
        .restore_topo(&record.indices, &record.before, false, &record.journal)
        .expect("material undo must apply");
    assert_eq!(session.reference_group_v(0), DVec3::ZERO);
    session
        .restore_topo(&record.indices, &record.after, true, &record.journal)
        .expect("material redo must apply");
    assert_eq!(session.reference_group_v(0), DVec3::new(0.25, 0.5, 0.75));
}
