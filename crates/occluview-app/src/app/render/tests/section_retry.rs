//! Section render retry tests: a failed bridge-split slice stays requested.

use std::sync::Arc;

use eframe::egui;
use glam::Vec3;
use occluview_core::test_support::acquire_render_test_guard;
use occluview_render::{Offscreen, RenderError};

use crate::app::OccluViewApp;
use crate::app::test_support::{named_scene, test_app};
use crate::cut::cut_manipulator::DiscPose;
use crate::cut::section_view::{SectionPanelContent, SectionViewFrame};
use crate::i18n::LocaleManager;
use crate::ui::theme::metrics;

fn select_mesh_section(app: &mut OccluViewApp, ctx: &egui::Context, viewport: egui::Rect) {
    let panel = crate::cut::cut_ruler::section_panel_rect(viewport).expect("panel fits");
    // The view cells are the panel's bottom row: Lines, Mesh, then Snap apart.
    let y = panel.bottom() - metrics::WINDOW_PADDING_PX - metrics::WINDOW_CONTROL_HEIGHT_PX * 0.5;
    let unit = app.persistence.settings.unit_display;
    let gap = metrics::WINDOW_ROW_GAP_PX;
    let content_width = panel.width() - metrics::WINDOW_PADDING_PX * 2.0;
    let cell_width = (content_width - gap - metrics::WINDOW_GROUP_GAP_PX) / 3.0;
    let mesh_center =
        panel.left() + metrics::WINDOW_PADDING_PX + cell_width + gap + cell_width * 0.5;
    click_section_panel(app, ctx, viewport, egui::pos2(mesh_center, y), unit);
    if !app.workspace.scenes[0]
        .tools
        .bridge_split_section
        .wants_offscreen_slice()
    {
        panic!("the section panel did not switch to Mesh mode");
    }
}

fn click_section_panel(
    app: &mut OccluViewApp,
    ctx: &egui::Context,
    viewport: egui::Rect,
    pos: egui::Pos2,
    unit: crate::settings::UnitDisplay,
) {
    let locale = LocaleManager::for_tests();
    for pressed in [None, Some(true), Some(false)] {
        let mut events = vec![egui::Event::PointerMoved(pos)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            },
            |ui| {
                let scene = app.active_context().expect("live test scene");
                let _ = scene.tools.bridge_split_section.show(
                    ui,
                    SectionPanelContent {
                        viewport_rect: viewport,
                        section: None,
                        color_for: |_| egui::Color32::WHITE,
                        locale: &locale,
                        unit,
                    },
                );
            },
        )
        .drop_without_applying_deltas();
    }
}

/// Give the app a faulted renderer; `false` on a machine without a GPU adapter.
fn fault_offscreen(app: &mut OccluViewApp) -> bool {
    let offscreen = match pollster::block_on(Offscreen::new_prefer_hardware()) {
        Ok(offscreen) => offscreen,
        Err(RenderError::NoAdapter) => {
            occluview_core::test_support::report_gpu_test_skip(
                "a_failed_bridge_section_render_requests_the_slice_again",
                "no GPU adapter",
            );
            return false;
        }
        Err(error) => panic!("offscreen renderer initialization failed: {error:?}"),
    };
    let device = offscreen.renderer().device();
    drop(device.create_texture(&eframe::wgpu::TextureDescriptor {
        label: Some("zero width section fault"),
        size: eframe::wgpu::Extent3d {
            width: 0,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: eframe::wgpu::TextureDimension::D2,
        format: eframe::wgpu::TextureFormat::Rgba8Unorm,
        usage: eframe::wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }));
    assert!(
        offscreen.renderer().is_gpu_faulted(),
        "the invalid texture must latch the offscreen renderer fault"
    );
    app.workspace.scenes[0].render.offscreen = Some(offscreen);
    true
}

#[test]
fn a_failed_bridge_section_render_requests_the_slice_again() {
    let _gpu = acquire_render_test_guard("render");
    let mut app = test_app("bridge-section-retry");
    let scene = Arc::new(named_scene("jaw", 0.0));
    app.workspace.scenes[0].document.scene = Some(Arc::clone(&scene));
    app.workspace.scenes[0]
        .tools
        .bridge_split
        .start(&scene.meshes()[0]);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 820.0));
    let ctx = egui::Context::default();
    let pose = DiscPose {
        center: Vec3::ZERO,
        plane_normal: Vec3::Z,
        radius_mm: 4.0,
    };
    let frame = SectionViewFrame::new(pose, Vec3::Z).expect("a valid section frame");
    app.workspace.scenes[0]
        .tools
        .bridge_split_section
        .sync(Some(frame));
    select_mesh_section(&mut app, &ctx, viewport);
    assert!(
        app.workspace.scenes[0]
            .tools
            .bridge_split_section
            .wants_offscreen_slice(),
        "the panel must be in Mesh mode before the slice can be requested"
    );

    if !fault_offscreen(&mut app) {
        return;
    }
    assert!(
        app.active_context()
            .expect("live test scene")
            .offscreen_available(),
        "the failed attempt must pass the availability gate"
    );
    app.active_context()
        .expect("live test scene")
        .maybe_render_bridge_split_section(&ctx);

    assert!(
        app.workspace.scenes[0]
            .tools
            .bridge_split_section
            .take_needs_render(),
        "a failed section render must request the slice again, not leave it unrendered"
    );
}
