//! Headless PNG wireframes of the operator panels, written to target/i18n-shots.

#![allow(
    clippy::expect_used,
    reason = "Panel wireframe shots assert fixed fixture setup."
)]

use eframe::egui;
use glam::Vec3;
use occluview_core::{Mesh, SceneMesh};

use crate::align::brush::AlignBrush;
use crate::align::drag::DragConstraint;
use crate::align::panel::{AlignPanelView, AlignTab};
use crate::align::settings::AlignSettings;
use crate::align::tool::{AlignPoint, AlignTool};
use crate::mesh_editor::overlay::{
    EditorTab, MeshEditorHistoryState, MeshEditorPanelState, MeshEditorStatusState,
};
use crate::sculpt::tool::SculptToolKind;

const SCREEN: egui::Rect = egui::Rect::from_min_max(
    egui::Pos2::ZERO,
    egui::Pos2 {
        x: 1024.0,
        y: 768.0,
    },
);

fn frame(name: &str, mut draw: impl FnMut(&egui::Context)) {
    let ctx = egui::Context::default();
    ctx.set_visuals(crate::ui::theme::viewer_visuals(
        crate::settings::ThemePreference::Light,
    ));
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let input = || egui::RawInput {
        screen_rect: Some(SCREEN),
        ..Default::default()
    };
    // egui needs a layout pass to resolve window position and measured size.
    ctx.run_ui(input(), |ui| draw(ui.ctx()))
        .drop_without_applying_deltas();
    let output = ctx.run_ui(input(), |ui| draw(ui.ctx()));
    crate::dev::wireframes::save_shot_with_texts(name, &ctx, output, 1024, 768);
}

fn populated_align_tool() -> AlignTool {
    // The panel only needs stable mesh identities.
    let ids = [
        SceneMesh::new(Mesh::empty()).id(),
        SceneMesh::new(Mesh::empty()).id(),
    ];
    let mut tool = AlignTool::default();
    tool.arm();
    for x in [0.0, 1.0] {
        let point = AlignPoint {
            layer: ids[0],
            local: Vec3::new(x, 0.0, 0.0),
            normal: Vec3::Z,
        };
        let partner = AlignPoint {
            layer: ids[1],
            local: Vec3::new(x, 0.0, 0.0),
            normal: Vec3::Z,
        };
        let _ = tool.click(point);
        let _ = tool.click(partner);
    }
    tool
}

fn render_align(name: &str, tab: AlignTab, refined: bool, brush_open: bool) {
    frame(name, |ctx| {
        let tool = populated_align_tool();
        let mut settings = AlignSettings {
            show_deviation: refined,
            ..AlignSettings::default()
        };
        let mut constraint = DragConstraint::Free;
        let mut excluding = brush_open;
        let mut drop_pending = false;
        let mut open_tab = tab;
        let roles = Some(crate::align::panel::roles::AlignRoles {
            moving: "upper-arch-scan.stl".to_owned(),
            fixed: "lower-arch-scan.stl".to_owned(),
            implied: false,
            moving_tint: MOVING_TINT,
            fixed_tint: FIXED_TINT,
        });
        let brush_roles = Some(crate::align::panel::roles::AlignRoles {
            moving: "upper-arch-scan.stl".to_owned(),
            fixed: "lower-arch-scan.stl".to_owned(),
            implied: false,
            moving_tint: MOVING_TINT,
            fixed_tint: FIXED_TINT,
        });
        let _ = crate::align::panel::show(
            ctx,
            SCREEN,
            egui::Id::new("panel-shot-scene"),
            AlignPanelView {
                tool: &tool,
                layer_count: 2,
                settings: &mut settings,
                constraint: &mut constraint,
                excluding: &mut excluding,
                drop_pending: &mut drop_pending,
                status: Some("Best fit matching complete"),
                fit: if refined {
                    crate::align::panel::FitState::Ready
                } else {
                    crate::align::panel::FitState::NotReady
                },
                roles,
                worker: crate::align::panel::WorkerState {
                    busy: false,
                    worker_failed: false,
                },
                history: crate::align::panel::HistoryState {
                    moved: true,
                    can_undo: true,
                    can_redo: false,
                },
                tab: &mut open_tab,
            },
            &crate::i18n::LocaleManager::for_tests(),
        );
        if brush_open {
            let mut brush = AlignBrush::default();
            brush.set_armed(true);
            let _ = crate::align::panel::brush::show(
                ctx,
                egui::Id::new("panel-shot-scene"),
                crate::align::panel::brush::BrushPanelView {
                    viewport_rect: SCREEN,
                    layer_count: 2,
                    brush: &mut brush,
                    roles: brush_roles.as_ref(),
                    enabled: true,
                    locale: &crate::i18n::LocaleManager::for_tests(),
                },
            );
        }
    });
}

#[test]
fn align_and_mesh_editor_wireframes_for_visual_review() {
    render_align(
        "audit-align-automatic",
        AlignTab::Automatically,
        true,
        false,
    );
    render_align("audit-align-manual", AlignTab::Manually, false, false);
    render_align("audit-align-brush", AlignTab::Automatically, true, true);

    frame("audit-mesh-editor", |ctx| {
        let state = MeshEditorPanelState {
            selected_face_count: 12,
            history: MeshEditorHistoryState {
                undo: true,
                redo: true,
            },
            status: MeshEditorStatusState {
                dirty: true,
                ..Default::default()
            },
            active_tab: EditorTab::EditMesh,
            ..Default::default()
        };
        let locale = crate::i18n::LocaleManager::for_tests();
        let _ = crate::mesh_editor::overlay::show(
            ctx,
            crate::app::workspace::id::SceneKey::INITIAL,
            SCREEN,
            state,
            &locale,
        );
    });

    frame("audit-sculpt-editor", |ctx| {
        let state = MeshEditorPanelState {
            sculpt_armed: Some(SculptToolKind::Smooth),
            status: MeshEditorStatusState {
                sculpt_pending: true,
                dirty: true,
                ..Default::default()
            },
            active_tab: EditorTab::Sculpt,
            ..Default::default()
        };
        let locale = crate::i18n::LocaleManager::for_tests();
        let _ = crate::mesh_editor::overlay::show(
            ctx,
            crate::app::workspace::id::SceneKey::INITIAL,
            SCREEN,
            state,
            &locale,
        );
    });
}

const MOVING_TINT: egui::Color32 = egui::Color32::from_rgb(122, 176, 214);
const FIXED_TINT: egui::Color32 = egui::Color32::from_rgb(229, 205, 160);

/// The Align window in one state, as the operator meets it.
struct AlignShot {
    name: &'static str,
    tab: AlignTab,
    pairs: usize,
    fit: crate::align::panel::FitState,
    brush_open: bool,
}

#[allow(clippy::too_many_lines, reason = "one list of review frames")]
fn draw_align(ctx: &egui::Context, shot: &AlignShot, locale: &crate::i18n::LocaleManager) {
    let ids = [
        SceneMesh::new(Mesh::empty()).id(),
        SceneMesh::new(Mesh::empty()).id(),
    ];
    let mut tool = AlignTool::default();
    tool.arm();
    tool.imply_pair(&ids);
    for x in [0.0, 1.0, 2.0].into_iter().take(shot.pairs) {
        for layer in ids {
            let _ = tool.click(AlignPoint {
                layer,
                local: Vec3::new(x, 0.0, 0.0),
                normal: Vec3::Z,
            });
        }
    }
    let ready = shot.fit.ready();
    let mut settings = AlignSettings {
        show_deviation: ready,
        ..AlignSettings::default()
    };
    let mut constraint = DragConstraint::Free;
    let mut excluding = shot.brush_open;
    let mut drop_pending = false;
    let mut tab = shot.tab;
    let roles = || crate::align::panel::roles::AlignRoles {
        moving: "big-moving.stl".to_owned(),
        fixed: "big.stl".to_owned(),
        implied: shot.pairs == 0,
        moving_tint: MOVING_TINT,
        fixed_tint: FIXED_TINT,
    };
    let status = match shot.fit {
        crate::align::panel::FitState::Ready => {
            Some(locale.tr(crate::i18n::message_id!("align-status-refined")))
        }
        crate::align::panel::FitState::Seated => {
            Some(locale.tr(crate::i18n::message_id!("align-status-aligned")))
        }
        _ => None,
    };
    let _ = crate::align::panel::show(
        ctx,
        ctx.content_rect(),
        egui::Id::new("panel-frame-scene"),
        AlignPanelView {
            tool: &tool,
            layer_count: 2,
            settings: &mut settings,
            constraint: &mut constraint,
            excluding: &mut excluding,
            drop_pending: &mut drop_pending,
            status: status.as_deref(),
            fit: shot.fit,
            roles: Some(roles()),
            worker: crate::align::panel::WorkerState {
                busy: false,
                worker_failed: false,
            },
            history: crate::align::panel::HistoryState {
                moved: ready,
                can_undo: ready,
                can_redo: false,
            },
            tab: &mut tab,
        },
        locale,
    );
    if shot.brush_open {
        let mut brush = AlignBrush::default();
        brush.set_armed(true);
        let roles = roles();
        let _ = crate::align::panel::brush::show(
            ctx,
            egui::Id::new("panel-frame-scene"),
            crate::align::panel::brush::BrushPanelView {
                viewport_rect: ctx.content_rect(),
                layer_count: 2,
                brush: &mut brush,
                roles: Some(&roles),
                enabled: true,
                locale,
            },
        );
    }
}

#[allow(clippy::too_many_lines, reason = "one list of review frames")]
#[test]
#[ignore = "writes review PNGs; run by name"]
fn panel_frames() {
    use crate::align::panel::FitState;
    use crate::settings::ThemePreference;

    let shot = |name, tab, pairs, fit, brush_open| AlignShot {
        name,
        tab,
        pairs,
        fit,
        brush_open,
    };
    let shots = [
        shot(
            "align-start",
            AlignTab::Automatically,
            0,
            FitState::NotReady,
            false,
        ),
        shot(
            "align-ready",
            AlignTab::Automatically,
            3,
            FitState::NotReady,
            false,
        ),
        shot(
            "align-seated",
            AlignTab::Automatically,
            3,
            FitState::Seated,
            false,
        ),
        shot(
            "align-fitted",
            AlignTab::Automatically,
            3,
            FitState::Ready,
            false,
        ),
        shot(
            "align-manual",
            AlignTab::Manually,
            0,
            FitState::NotReady,
            false,
        ),
        shot(
            "align-brush",
            AlignTab::Automatically,
            3,
            FitState::NotReady,
            true,
        ),
    ];
    let size = egui::vec2(1280.0, 720.0);
    for language in ["en", "ru", "de"] {
        let locale = crate::i18n::LocaleManager::for_tests_in(&[language]);
        for case in &shots {
            super::panel_frames::render(
                &format!("{}-{language}", case.name),
                size,
                ThemePreference::Light,
                |ctx| draw_align(ctx, case, &locale),
            );
        }
        for (name, tab) in [
            ("edit-mesh", EditorTab::EditMesh),
            ("sculpt", EditorTab::Sculpt),
        ] {
            super::panel_frames::render(
                &format!("{name}-{language}"),
                size,
                ThemePreference::Light,
                |ctx| {
                    let state = MeshEditorPanelState {
                        selected_face_count: 12,
                        history: MeshEditorHistoryState {
                            undo: true,
                            redo: false,
                        },
                        status: MeshEditorStatusState {
                            dirty: true,
                            ..Default::default()
                        },
                        active_tab: tab,
                        ..Default::default()
                    };
                    let _ = crate::mesh_editor::overlay::show(
                        ctx,
                        crate::app::workspace::id::SceneKey::INITIAL,
                        ctx.content_rect(),
                        state,
                        &locale,
                    );
                },
            );
        }
    }
    let dark = crate::i18n::LocaleManager::for_tests();
    super::panel_frames::render("align-fitted-dark", size, ThemePreference::Dark, |ctx| {
        draw_align(ctx, &shots[2], &dark);
    });
}
