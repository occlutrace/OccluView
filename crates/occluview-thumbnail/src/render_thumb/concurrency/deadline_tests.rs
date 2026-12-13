use super::*;

#[test]
fn a_finished_message_received_at_the_deadline_is_not_a_bitmap() {
    let deadline = Instant::now() + Duration::from_secs(30);
    let (sent, received) = mpsc::sync_channel(1);
    sent.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
        vec![1, 2, 3, 4],
    )))
        .expect("queue the worker response");
    let ThumbnailJobProgress::Finished(value) =
        received.recv().expect("receive the queued response")
    else {
        panic!("expected a finished response");
    };

    let outcome = finished_message_outcome(deadline, deadline, false, value);
    assert!(matches!(outcome, ThumbnailJobOutcome::SetupTimedOut));
}

#[test]
fn a_finished_message_after_preparation_is_a_render_timeout() {
    let deadline = Instant::now() + Duration::from_secs(30);
    let (sent, received) = mpsc::sync_channel(1);
    sent.send(ThumbnailJobProgress::Finished(ThumbnailAttempt::Bitmap(
        vec![1, 2, 3, 4],
    )))
        .expect("queue the worker response");
    let ThumbnailJobProgress::Finished(value) =
        received.recv().expect("receive the queued response")
    else {
        panic!("expected a finished response");
    };

    let outcome = finished_message_outcome(deadline, deadline, true, value);
    assert!(matches!(outcome, ThumbnailJobOutcome::RenderTimedOut));
}
