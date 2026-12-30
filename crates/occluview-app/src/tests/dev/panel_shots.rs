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
        });
        let brush_roles = Some(crate::align::panel::roles::AlignRoles {
            moving: "upper-arch-scan.stl".to_owned(),
            fixed: "lower-arch-scan.stl".to_owned(),
            implied: false,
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
