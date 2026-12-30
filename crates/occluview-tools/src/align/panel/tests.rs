//! Tests for Align panel controls, placement and tooltips.

use eframe::egui;
use glam::Vec3;

use occluview_core::test_support::simple_triangle_mesh;
use occluview_core::{Scene, SceneMesh};

use crate::align::drag::DragConstraint;
use crate::align::settings::AlignSettings;
use crate::align::tool::{AlignPoint, AlignTool};
use crate::ui::chip::ChipState;

#[test]
fn unavailable_alignment_controls_expose_disabled_responses_for_tooltips() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        for enabled in [false, true, false] {
            let chip =
                crate::ui::chip::chip(ui, 100.0, None, "Back", ChipState::new(enabled, false));
            let fit = super::fit_button(
                ui,
                super::FitButtonSpec {
                    width: 200.0,
                    icon: crate::ui::icons::AppIcon::AlignFit,
                    label: "Align",
                    enabled,
                    primary: true,
                },
            );
            assert_eq!(chip.enabled(), enabled, "history and brush controls");
            assert_eq!(fit.enabled(), enabled, "fit refusal tooltips");
            if !enabled {
                assert!(!chip.clicked() && !fit.clicked());
            }
        }
    });
    output.textures_delta.clear();
}

#[test]
fn align_window_opens_clear_of_layers_at_normal_and_narrow_widths() {
    for width in [600.0, 1024.0, 1600.0] {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 768.0));
        let layers = crate::layers_overlay::layer_overlay_rect(viewport, 2);
        let top_left = super::panel_default_pos(viewport, 2);
        let panel = egui::Rect::from_min_size(top_left, egui::vec2(super::WINDOW_WIDTH, 400.0));
        assert!(
            viewport.contains_rect(panel),
            "{width}: panel leaves viewport"
        );
        assert!(!panel.intersects(layers), "{width}: panel covers Layers");
    }
}

#[test]
fn previously_opened_align_window_reanchors_after_narrowing() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 720.0));
    let old_rect = egui::Rect::from_min_size(egui::pos2(425.0, 50.0), egui::vec2(308.0, 468.0));
    assert!(super::panel_needs_reanchor(Some(old_rect), viewport, 2));

    let new_rect = egui::Rect::from_min_size(
        super::panel_default_pos(viewport, 2),
        egui::vec2(super::WINDOW_WIDTH, 468.0),
    );
    assert!(viewport.contains_rect(new_rect));
    assert!(!new_rect.intersects(crate::layers_overlay::layer_overlay_rect(viewport, 2)));
    assert!(!super::panel_needs_reanchor(Some(new_rect), viewport, 2));
}

#[test]
fn a_saved_panel_inside_the_viewport_but_over_the_layer_list_reanchors() {
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let layers = crate::layers_overlay::layer_overlay_rect(viewport, 2);
    let over_layers = egui::Rect::from_min_size(layers.min, egui::vec2(1.0, 1.0));
    assert!(viewport.contains_rect(over_layers));
    assert!(super::panel_needs_reanchor(Some(over_layers), viewport, 2));
}

/// Labels AccessKit received for one render.
fn panel_control_labels(
    ctx: &egui::Context,
    tab: super::AlignTab,
    locale: &crate::i18n::LocaleManager,
) -> Vec<String> {
    panel_controls(ctx, tab, false, locale)
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

/// Labels and disabled state AccessKit received for one render.
fn panel_controls(
    ctx: &egui::Context,
    tab: super::AlignTab,
    busy: bool,
    locale: &crate::i18n::LocaleManager,
) -> Vec<(String, bool)> {
    let tool = AlignTool::default();
    let mut settings = AlignSettings::default();
    let mut constraint = DragConstraint::default();
    let mut excluding = false;
    let mut drop_pending = false;
    let mut open_tab = tab;
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1024.0, 768.0));
    let raw = egui::RawInput {
        screen_rect: Some(viewport),
        ..Default::default()
    };
    let mut output = ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        let _ = super::show(
            &ctx,
            viewport,
            egui::Id::new("align-panel-test-scene"),
            super::AlignPanelView {
                tool: &tool,
                layer_count: 2,
                settings: &mut settings,
                constraint: &mut constraint,
                excluding: &mut excluding,
                drop_pending: &mut drop_pending,
                status: None,
                fit: super::FitState::NotReady,
                roles: None,
                worker: super::WorkerState {
                    busy,
                    worker_failed: false,
                },
                history: super::HistoryState {
                    moved: false,
                    can_undo: false,
                    can_redo: false,
                },
                tab: &mut open_tab,
            },
            locale,
        );
    });
    // Textures are unused: the frame is inspected, not painted.
    output.textures_delta.clear();
    output
        .platform_output
        .accesskit_update
        .map(|update| {
            update
                .nodes
                .iter()
                .filter_map(|(_, node)| {
                    node.label()
                        .map(|label| (label.to_string(), node.is_disabled()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn settled_manual_controls(busy: bool, locale: &crate::i18n::LocaleManager) -> Vec<(String, bool)> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let _ = panel_controls(&ctx, super::AlignTab::Manually, busy, locale);
    panel_controls(&ctx, super::AlignTab::Manually, busy, locale)
}

#[test]
fn manual_drag_constraints_disable_while_a_job_runs() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let label = locale.tr(crate::i18n::message_id!("align-constraint-free"));

    let busy = settled_manual_controls(true, &locale);
    assert!(
        busy.iter()
            .any(|(name, disabled)| name == &label && *disabled),
        "a running job must disable the manual drag constraints: {busy:?}"
    );
    let idle = settled_manual_controls(false, &locale);
    assert!(
        idle.iter()
            .any(|(name, disabled)| name == &label && !*disabled),
        "the manual drag constraints must be usable when idle: {idle:?}"
    );
}

#[test]
fn the_exclusion_brush_is_offered_on_the_automatic_tab_only() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let brush = locale.tr(crate::i18n::message_id!("align-exclude"));

    for (tab, expected) in [
        (super::AlignTab::Automatically, true),
        (super::AlignTab::Manually, false),
    ] {
        let labels = panel_control_labels(&ctx, tab, &locale);
        assert!(
            !labels.is_empty(),
            "{tab:?}: the window has to render controls before this checks anything"
        );
        assert_eq!(
            labels.contains(&brush),
            expected,
            "{tab:?}: exclusion brush present={expected}, controls={labels:?}"
        );
    }
}

#[test]
fn the_coarse_fit_button_recovers_after_busy_and_failed_frames() {
    let mut scene = Scene::new();
    for _ in 0..2 {
        scene.add(SceneMesh::new(
            simple_triangle_mesh(None).expect("triangle mesh"),
        ));
    }
    let moving = scene.meshes()[0].id();
    let fixed = scene.meshes()[1].id();
    let locale = crate::i18n::LocaleManager::for_tests();
    let target = locale.tr(crate::i18n::message_id!("align-fit-perform"));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut observed_disabled = None;
    let mut rendered_disabled = |tool: &AlignTool, busy: bool, failed: bool| {
        observed_disabled = None;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 400.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            let next = super::NextStep::Align;
            let _ = super::fit_buttons(ui, tool, next, !busy && !failed, busy, &locale);
        });
        output.textures_delta.clear();
        if let Some(update) = output.platform_output.accesskit_update
            && let Some((_, node)) = update
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(target.as_str()))
        {
            observed_disabled = Some(node.is_disabled());
        }
        observed_disabled.expect("the coarse-fit button must register with AccessKit")
    };

    let mut tool = AlignTool::default();
    tool.arm();
    assert!(rendered_disabled(&tool, false, false));
    for local in [Vec3::ZERO, Vec3::X] {
        tool.click(AlignPoint {
            layer: moving,
            local,
            normal: Vec3::Z,
        });
        tool.click(AlignPoint {
            layer: fixed,
            local,
            normal: Vec3::Z,
        });
        if tool.pairs().len() == 1 {
            assert!(rendered_disabled(&tool, false, false));
        }
    }
    assert!(
        !rendered_disabled(&tool, false, false),
        "two complete pairs enable coarse fit"
    );
    assert!(
        rendered_disabled(&tool, true, false),
        "a running job owns the pair"
    );
    assert!(
        !rendered_disabled(&tool, false, false),
        "completion or cancellation releases the button"
    );
    assert!(
        rendered_disabled(&tool, false, true),
        "a dead worker cannot accept jobs"
    );
    assert!(
        !rendered_disabled(&tool, false, false),
        "worker replacement restores the button"
    );
}

fn fit_frame(ctx: &egui::Context, tool: &AlignTool, events: Vec<egui::Event>) -> egui::FullOutput {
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
            let _ = super::fit_buttons(
                ui,
                tool,
                super::NextStep::Points,
                true,
                false,
                &crate::i18n::LocaleManager::for_tests(),
            );
        },
    );
    output.textures_delta.clear();
    output
}

#[test]
fn a_single_complete_pair_explains_that_two_pairs_are_required() {
    let mut scene = Scene::new();
    for _ in 0..2 {
        scene.add(SceneMesh::new(
            simple_triangle_mesh(None).expect("triangle mesh"),
        ));
    }
    let mut tool = AlignTool::default();
    tool.arm();
    for entry in scene.meshes() {
        tool.click(AlignPoint {
            layer: entry.id(),
            local: Vec3::ZERO,
            normal: Vec3::Z,
        });
    }
    assert_eq!(tool.pairs().len(), 1);
    assert!(tool.pending().is_none());
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let output = fit_frame(&ctx, &tool, Vec::new());
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Align" => {
                Some(text.pos + text.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("the coarse-fit button must be rendered");
    let _ = fit_frame(&ctx, &tool, vec![egui::Event::PointerMoved(pos)]);
    let output = fit_frame(&ctx, &tool, Vec::new());
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text().contains("needs at least two arrows")
        )),
        "a complete first pair must be told why it cannot fit yet"
    );
}

fn tab_key() -> egui::Event {
    egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Whether `output` holds a focus ring stroked in `ink`.
fn has_ring(shapes: &[egui::epaint::ClippedShape], ink: egui::Color32) -> bool {
    shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(rect) => {
            rect.stroke.color == ink
                && (rect.stroke.width - crate::ui::theme::metrics::FOCUS_STROKE_PX).abs() <= 0.01
        }
        _ => false,
    })
}

#[test]
fn a_focused_primary_align_button_shows_a_ring() {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(
        egui::RawInput {
            focused: true,
            events: vec![tab_key()],
            ..Default::default()
        },
        |ui| {
            super::fit_button(
                ui,
                super::FitButtonSpec {
                    width: 120.0,
                    icon: crate::ui::icons::AppIcon::Check,
                    label: "Done",
                    enabled: true,
                    primary: true,
                },
            );
        },
    );
    output.textures_delta.clear();

    let ink = crate::ui::theme::ThemeTokens::from_context(&ctx).on_accent();
    assert!(has_ring(&output.shapes, ink), "no ring on the accent fill");
}

#[test]
fn the_focused_influence_header_keeps_its_triangle_visible() {
    let ctx = egui::Context::default();
    ctx.set_visuals(crate::ui::theme::viewer_visuals(
        crate::settings::ThemePreference::Light,
    ));
    let locale = crate::i18n::LocaleManager::for_tests();
    let mut settings = AlignSettings::default();
    let mut reached_header = false;

    for _ in 0..3 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events: vec![tab_key()],
                ..Default::default()
            },
            |ui| super::settings::influence(ui, &mut settings, true, &locale),
        );
        output.textures_delta.clear();

        let tokens = crate::ui::theme::ThemeTokens::from_context(&ctx);
        for clipped in &output.shapes {
            if let egui::Shape::Path(path) = &clipped.shape
                && path.points.len() == 3
            {
                assert_eq!(path.fill, tokens.text(), "the triangle left the panel ink");
            }
        }
        reached_header |= has_ring(&output.shapes, tokens.accent());
    }

    assert!(reached_header, "Tab never showed focus on the header");
}

#[test]
fn the_filled_button_follows_the_next_step() {
    let mut scene = Scene::new();
    for _ in 0..2 {
        scene.add(SceneMesh::new(
            simple_triangle_mesh(None).expect("triangle mesh"),
        ));
    }
    let mut tool = AlignTool::default();
    tool.arm();
    let next = |fit, tool: &AlignTool| super::NextStep::automatic(fit, tool);
    assert_eq!(
        next(super::FitState::NotReady, &tool),
        super::NextStep::Points
    );
    for local in [Vec3::ZERO, Vec3::X] {
        for entry in scene.meshes() {
            tool.click(AlignPoint {
                layer: entry.id(),
                local,
                normal: Vec3::Z,
            });
        }
    }
    assert_eq!(
        next(super::FitState::NotReady, &tool),
        super::NextStep::Align
    );
    assert_eq!(
        next(super::FitState::Seated, &tool),
        super::NextStep::Refine
    );
    assert_eq!(next(super::FitState::Ready, &tool), super::NextStep::Done);
    assert_eq!(next(super::FitState::Unsure, &tool), super::NextStep::Done);
}
