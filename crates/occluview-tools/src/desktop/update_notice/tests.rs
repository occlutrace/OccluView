//! Tests for update notice polling, scheduling and dismissal.

use super::*;

fn text_color_for(output: &egui::FullOutput, needle: &str) -> Option<egui::Color32> {
    fn find(shape: &egui::Shape, needle: &str) -> Option<egui::Color32> {
        match shape {
            egui::Shape::Text(text) if text.galley.text().contains(needle) => {
                if let Some(color) = text.override_text_color {
                    return Some(color);
                }
                text.galley
                    .job
                    .sections
                    .first()
                    .map(|section| section.format.color)
                    .filter(|color| *color != egui::Color32::PLACEHOLDER)
                    .or(Some(text.fallback_color))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, needle)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| find(&clipped.shape, needle))
}

#[test]
fn update_titles_use_theme_ink_in_both_themes() {
    let locale = LocaleManager::for_tests();
    let title = locale.tr(message_id!("update-failed-title"));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    for preference in [
        crate::settings::ThemePreference::Light,
        crate::settings::ThemePreference::Dark,
    ] {
        let ctx = egui::Context::default();
        ctx.set_visuals(theme::viewer_visuals(preference));
        let expected = theme::ThemeTokens::from_context(&ctx).text();
        let mut next_phase = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                draw_failed(ui, &locale, "network unavailable", &mut next_phase);
            },
        );
        let color = text_color_for(&output, &title);
        output.textures_delta.clear();
        assert_eq!(
            color,
            Some(expected),
            "update title must use body ink in {preference:?}"
        );
    }
}

#[test]
fn worker_poll_schedule_requests_a_bounded_wakeup() {
    let ctx = egui::Context::default();
    let (sender, receiver) = mpsc::channel();
    ctx.set_request_repaint_callback(move |request| {
        let _ignored = sender.send(request.delay);
    });

    schedule_worker_poll(&ctx);

    let delay = receiver.recv_timeout(Duration::from_secs(1));
    assert!(
        delay.is_ok(),
        "repaint callback receives the worker wakeup: {delay:?}"
    );
    let Ok(delay) = delay else {
        panic!("required test setup or expected result was missing");
    };
    assert!(
        delay <= WORKER_POLL_INTERVAL,
        "the backend may wake sooner, but worker polling must never wait longer: {delay:?}"
    );
}

fn pending_manual_check() -> UpdateNotice {
    let (sender, receiver) = mpsc::channel();
    assert!(
        sender.send(Ok(None)).is_ok(),
        "the test receiver remains connected"
    );
    let mut notice = UpdateNotice::idle();
    notice.check_status = UpdateCheckStatus::Checking;
    notice.check_rx = Some(receiver);
    notice
}

#[test]
fn poll_turns_disconnected_check_worker_into_failure() {
    let (sender, receiver) = mpsc::channel();
    drop(sender);
    let mut notice = UpdateNotice::idle();
    notice.check_status = UpdateCheckStatus::Checking;
    notice.check_rx = Some(receiver);

    notice.poll(&egui::Context::default());

    assert!(matches!(
        notice.check_status(),
        UpdateCheckStatus::Failed(_)
    ));
    assert!(notice.check_rx.is_none());
}

#[test]
fn poll_finishes_a_manual_check_without_drawing() {
    let ctx = egui::Context::default();
    let mut notice = pending_manual_check();

    notice.poll(&ctx);

    assert_eq!(notice.check_status(), &UpdateCheckStatus::Current);
    assert!(notice.check_rx.is_none());
}

#[test]
fn poll_turns_disconnected_download_into_failure() {
    let (sender, receiver) = mpsc::channel();
    drop(sender);
    let mut notice = UpdateNotice::idle();
    notice.download_rx = Some(receiver);

    notice.poll(&egui::Context::default());

    assert!(matches!(notice.phase, Phase::Failed(_)));
    assert!(notice.download_rx.is_none());
}

#[test]
fn show_does_not_consume_worker_events() {
    let ctx = egui::Context::default();
    let mut notice = pending_manual_check();
    notice.phase = Phase::Failed("network unavailable".to_string());
    let locale = LocaleManager::for_tests();

    ctx.run_ui(egui::RawInput::default(), |ui| {
        notice.show(ui.ctx(), &locale, true);
    })
    .drop_without_applying_deltas();

    assert_eq!(notice.check_status(), &UpdateCheckStatus::Checking);
    assert!(notice.check_rx.is_some());
    notice.poll(&ctx);
    assert_eq!(notice.check_status(), &UpdateCheckStatus::Current);
}

#[test]
fn a_failed_manual_check_remains_a_failure() {
    let mut notice = UpdateNotice::idle();
    notice.finish_check(Err(UpdateError::Http("network unavailable".to_string())));

    assert_eq!(
        notice.check_status(),
        &UpdateCheckStatus::Failed("update check failed: network unavailable".to_string())
    );
}

#[test]
fn skipping_an_offer_dismisses_the_notice_and_updates_the_settings_status() {
    let mut notice = UpdateNotice::idle();
    notice.phase = Phase::Failed("download failed".to_string());
    notice.check_status = UpdateCheckStatus::Available("1.2.3".to_string());

    notice.mark_skipped("1.2.3".to_string());

    assert_eq!(
        notice.check_status(),
        &UpdateCheckStatus::Skipped("1.2.3".to_string())
    );
    assert!(matches!(notice.phase, Phase::Dismissed));
}

#[test]
fn a_disconnected_download_worker_becomes_a_failure() {
    let (sender, receiver) = mpsc::channel();
    drop(sender);
    let mut phase = Phase::Idle;

    let outcome = drain_download_events(&mut phase, &receiver);

    assert!(outcome.finished);
    assert!(matches!(phase, Phase::Failed(_)));
}

#[test]
fn poll_surfaces_a_queued_download_failure_and_clears_the_receiver() {
    let (sender, receiver) = mpsc::channel();
    assert!(
        sender
            .send(DownloadEvent::Failed("download failed".to_string()))
            .is_ok()
    );
    let mut notice = UpdateNotice::idle();
    notice.phase = Phase::Failed("previous".to_string());
    notice.download_rx = Some(receiver);

    notice.poll(&egui::Context::default());

    let message = match &notice.phase {
        Phase::Failed(message) => message.as_str(),
        _ => panic!("the queued download failure must replace the phase"),
    };
    assert_eq!(message, "download failed");
    assert!(notice.download_rx.is_none());
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The permille arithmetic yields exact binary fractions for these inputs."
)]
fn progress_fraction_is_zero_without_a_usable_total() {
    assert_eq!(progress_fraction(0, None), 0.0);
    assert_eq!(progress_fraction(10, Some(0)), 0.0);
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The permille arithmetic yields exact binary fractions for these inputs."
)]
fn progress_fraction_saturates_when_received_exceeds_total() {
    assert_eq!(progress_fraction(1500, Some(1000)), 1.0);
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "The permille arithmetic yields exact binary fractions for these inputs."
)]
fn progress_fraction_is_half_for_equal_parts() {
    assert_eq!(progress_fraction(1, Some(2)), 0.5);
}

#[test]
#[expect(
    clippy::float_cmp,
    reason = "Half of a total is the exact binary fraction 0.5."
)]
fn audit_tools_124_1_progress_fraction_large_total_is_half() {
    let total = 4_000_000_000_000_000_000_u64;
    let half = 2_000_000_000_000_000_000_u64;
    assert_eq!(progress_fraction(half, Some(total)), 0.5);
}
