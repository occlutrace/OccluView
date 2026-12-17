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
