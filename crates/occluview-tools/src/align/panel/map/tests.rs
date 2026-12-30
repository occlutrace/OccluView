use super::*;

#[test]
fn nonfinite_heatmap_limits_cannot_panic_or_reach_the_range_widgets() {
    for (scale_mm, min_display_mm) in [
        (f64::NAN, 0.0),
        (0.05, f64::NAN),
        (f64::INFINITY, f64::NEG_INFINITY),
        (f64::NEG_INFINITY, f64::INFINITY),
    ] {
        let ctx = egui::Context::default();
        let mut settings = AlignSettings {
            scale_mm,
            min_display_mm,
            ..AlignSettings::default()
        };
        let _ = heatmap_frame(&ctx, &mut settings, true, false, Vec::new());
        assert!(settings.scale_mm.is_finite());
        assert!(settings.min_display_mm.is_finite());
        assert!((0.001..=DISPLAY_MAX_MM).contains(&settings.scale_mm));
        assert!((0.0..=settings.scale_mm - 0.001).contains(&settings.min_display_mm));
    }
}

fn heatmap_frame(
    ctx: &egui::Context,
    settings: &mut AlignSettings,
    ready: bool,
    worker_failed: bool,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 400.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            let gates = HeatmapGates {
                fit_ready: ready,
                enabled: false,
                worker_failed,
            };
            let locale = crate::i18n::LocaleManager::for_tests();
            let _ = toggle(ui, 120.0, settings, gates, &locale);
            let _ = range(ui, settings, gates, &locale);
        },
    );
    output.textures_delta.clear();
    output
}

#[test]
fn disabled_heatmap_explains_missing_refinement_or_busy_measurement() {
    for (ready, worker_failed, expected) in [
        (false, false, "Run Best fit matching first"),
        (true, false, "Measuring…"),
        (true, true, "Alignment worker stopped"),
    ] {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| {
            style.interaction.tooltip_delay = 0.0;
            style.interaction.show_tooltips_only_when_still = false;
        });
        let mut settings = AlignSettings::default();
        let output = heatmap_frame(&ctx, &mut settings, ready, worker_failed, Vec::new());
        let position = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Heatmap" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        });
        assert!(position.is_some(), "the heatmap toggle must be rendered");
        let Some(pos) = position else { return };
        let _ = heatmap_frame(
            &ctx,
            &mut settings,
            ready,
            worker_failed,
            vec![egui::Event::PointerMoved(pos)],
        );
        let output = heatmap_frame(&ctx, &mut settings, ready, worker_failed, Vec::new());
        assert!(
            output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.text().contains(expected)
            )),
            "disabled heatmap must explain its current state: {expected}",
        );
    }
}
