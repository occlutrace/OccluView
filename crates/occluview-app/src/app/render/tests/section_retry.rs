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

/// Click positions tested across the section header row, in points.
const HEADER_SCAN_STEP_PX: f32 = 8.0;
/// Number of header positions tried before giving up on the Mesh control.
const HEADER_SCAN_STEPS: u16 = 16;

fn select_mesh_section(app: &mut OccluViewApp, ctx: &egui::Context, viewport: egui::Rect) {
    let panel = crate::cut::cut_ruler::section_panel_rect(viewport).expect("panel fits");
    let image = crate::cut::cut_ruler::section_image_rect_for(viewport).expect("panel image fits");
    let header_top = panel.top() + metrics::SPACE_S;
    let y = f32::midpoint(header_top, image.top());
    let unit = app.persistence.settings.unit_display;
    let start = panel.left() + metrics::SPACE_S;
    for step in 0..HEADER_SCAN_STEPS {
        let x = start + f32::from(step) * HEADER_SCAN_STEP_PX;
        if x > panel.right() - 70.0 {
            break;
        }
        click_section_panel(app, ctx, viewport, egui::pos2(x, y), unit);
        if app.workspace.scenes[0]
            .tools
            .bridge_split_section
            .wants_offscreen_slice()
        {
            return;
        }
    }
    panic!("the section panel did not switch to Mesh mode");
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

fn fault_offscreen(app: &mut OccluViewApp) {
    let offscreen = match pollster::block_on(Offscreen::new_prefer_hardware()) {
        Ok(offscreen) => offscreen,
        Err(RenderError::NoAdapter) => return,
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

    fault_offscreen(&mut app);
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
