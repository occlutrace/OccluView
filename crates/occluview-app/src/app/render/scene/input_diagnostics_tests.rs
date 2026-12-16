//! Scene input diagnostics tests: tracing of input routing and workspace focus state.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tracing_subscriber::prelude::*;

use crate::app::app_test_support::named_scene;
use crate::app::information_dialog::InformationDialog;
use crate::app::workspace::commands::SplitSide;
use crate::measure::tool::MeasureMode;
use crate::viewer::project_world_to_viewport;

use super::test_support::{
    frame, frame_with_focus, input_app, key, pointer_button, secondary_button, secondary_menu,
};

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one test checks logging across the viewport press gate states"
)]
fn blocked_viewport_presses_log_once_until_the_gate_changes() -> anyhow::Result<()> {
    let _dispatch = crate::test_support::lock_tracing_dispatch();
    let diagnostics = DiagnosticCapture::default();
    let subscriber = tracing_subscriber::registry().with(diagnostics.clone());
    tracing::subscriber::with_default(subscriber, || -> anyhow::Result<()> {
        let ctx = egui::Context::default();
        let mut app = input_app(&ctx);
        let model = named_scene("surface", 0.0);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .set_scene(model, true);
        let _ = secondary_menu(&mut app, &ctx, egui::pos2(900.0, 700.0));
        let scene = &app.workspace.scenes[0];
        let viewport = scene
            .presentation
            .viewport_context_menu
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("viewport response"))?
            .0
            .rect;
        let camera = scene
            .render
            .camera
            .ok_or_else(|| anyhow::anyhow!("camera"))?;
        let (point, _) = project_world_to_viewport(&camera, viewport, glam::vec3(0.25, 0.25, 0.0))
            .ok_or_else(|| anyhow::anyhow!("mesh projection"))?;
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
        frame(&mut app, &ctx, vec![]);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .tools
            .measure
            .arm(MeasureMode::Ruler);
        frame_with_focus(&mut app, &ctx, vec![], false);
        for _ in 0..2 {
            for pressed in [true, false] {
                frame_with_focus(
                    &mut app,
                    &ctx,
                    vec![pointer_button(point, egui::PointerButton::Primary, pressed)],
                    false,
                );
            }
        }
        let scene = &app.workspace.scenes[0];
        assert!(scene.tools.measure.is_active());
        assert!(scene.tools.measure.pending_anchor().is_none());
        assert!(scene.tools.measure.ruler_segments().is_empty());
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .tools
            .measure
            .disarm();

        let events = diagnostics.snapshot()?;
        let skipped = skipped_input_events(&events);
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].level, tracing::Level::DEBUG);
        assert_eq!(skipped[0].field("window_focused"), Some("false"));
        assert_eq!(skipped[0].field("active_scene_id"), Some("1"));
        assert_eq!(skipped[0].field("scene_id"), Some("1"));
        assert_eq!(skipped[0].field("modal_dialog_open"), Some("false"));
        assert_eq!(skipped[0].field("input_route"), Some("Suppressed"));
        assert_eq!(skipped[0].field("capture_present"), Some("false"));
        app.ui.information_dialog = InformationDialog::About;
        for pressed in [true, false] {
            frame_with_focus(
                &mut app,
                &ctx,
                vec![secondary_button(point, pressed)],
                false,
            );
        }
        let events = diagnostics.snapshot()?;
        let skipped = skipped_input_events(&events);
        assert_eq!(skipped.len(), 2);
        assert_eq!(skipped[1].field("modal_dialog_open"), Some("true"));
        app.ui.information_dialog = InformationDialog::None;
        frame_with_focus(&mut app, &ctx, vec![egui::Event::WindowFocused(true)], true);
        for pressed in [true, false] {
            frame_with_focus(
                &mut app,
                &ctx,
                vec![secondary_button(point, pressed)],
                false,
            );
        }
        assert_eq!(skipped_input_events(&diagnostics.snapshot()?).len(), 3);
        for pressed in [true, false] {
            frame_with_focus(
                &mut app,
                &ctx,
                vec![secondary_button(egui::pos2(900.0, 5.0), pressed)],
                false,
            );
        }
        assert_eq!(skipped_input_events(&diagnostics.snapshot()?).len(), 3);
        frame_with_focus(&mut app, &ctx, vec![egui::Event::WindowFocused(true)], true);
        app.active_context()
            .ok_or_else(|| anyhow::anyhow!("active scene"))?
            .queue_new_scene(SplitSide::Right);
        frame(&mut app, &ctx, vec![]);
        let capture_point = egui::pos2(viewport.center().x + viewport.width() / 4.0, point.y);
        frame(&mut app, &ctx, vec![secondary_button(capture_point, true)]);
        frame(
            &mut app,
            &ctx,
            vec![pointer_button(
                egui::pos2(400.0, 700.0),
                egui::PointerButton::Primary,
                true,
            )],
        );
        let events = diagnostics.snapshot()?;
        assert!(
            skipped_input_events(&events).iter().any(|event| {
                event.field("scene_id") == Some("1")
                    && event.field("active_scene_id") == Some("2")
                    && event.field("is_active") == Some("false")
                    && event.field("input_route") == Some("Captured")
                    && event.field("capture_present") == Some("true")
                    && event.field("capture_scene_id") == Some("2")
            }),
            "a blocked peer press must identify the captured scene in structured fields"
        );
        Ok(())
    })
}

#[derive(Clone, Debug)]
struct CapturedDiagnostic {
    level: tracing::Level,
    fields: BTreeMap<&'static str, String>,
}

impl CapturedDiagnostic {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }
}

#[derive(Clone, Default)]
struct DiagnosticCapture(Arc<Mutex<Vec<CapturedDiagnostic>>>);

impl DiagnosticCapture {
    fn snapshot(&self) -> anyhow::Result<Vec<CapturedDiagnostic>> {
        self.0
            .lock()
            .map(|events| events.clone())
            .map_err(|_| anyhow::anyhow!("diagnostic capture lock"))
    }
}

fn skipped_input_events(events: &[CapturedDiagnostic]) -> Vec<&CapturedDiagnostic> {
    events
        .iter()
        .filter(|event| event.field("event") == Some("viewport_tool_input_skipped"))
        .collect()
}

#[derive(Default)]
struct DiagnosticFieldVisitor(BTreeMap<&'static str, String>);

impl tracing::field::Visit for DiagnosticFieldVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let rendered = format!("{value:?}");
        let value = rendered
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(&rendered);
        self.0.insert(field.name(), value.to_owned());
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }
}

impl<S> tracing_subscriber::Layer<S> for DiagnosticCapture
where
    S: tracing::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut visitor = DiagnosticFieldVisitor::default();
        event.record(&mut visitor);
        if let Ok(mut events) = self.0.lock() {
            events.push(CapturedDiagnostic {
                level: *event.metadata().level(),
                fields: visitor.0,
            });
        }
    }
}
