//! GPU error dialog tests: a second error waits for the open dialog, and the
//! retry command still runs while that dialog is open.

use eframe::{egui, wgpu};
use occluview_core::test_support::acquire_render_test_guard;

use crate::app::state_ui::AppErrorAction;
use crate::app::test_support::{live_viewport_on_gpu, test_app};
use crate::app::workspace::commands::WorkspaceCommand;
use crate::i18n::message_id;

fn inject_gpu_error(device: &wgpu::Device, label: &str) {
    drop(device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: 0,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }));
}

#[test]
fn a_second_gpu_error_waits_for_the_open_dialog_and_the_retry_still_runs() {
    let _gpu = acquire_render_test_guard("render");
    let Some((state, viewport)) = live_viewport_on_gpu("two-gpu-errors-while-dialog-open") else {
        return;
    };
    let mut app = test_app("gpu-errors-defer");
    let key = app.workspace.scenes[0].key;
    app.workspace.scenes[0].render.live_viewport = Some(viewport);
    let ctx = egui::Context::default();

    inject_gpu_error(&state.device, "first gpu error");
    assert!(
        app.active_context()
            .expect("live test scene")
            .poll_gpu_errors(),
        "the first GPU error must surface the recovery dialog"
    );
    assert_eq!(
        app.ui
            .app_error
            .as_ref()
            .expect("the first error dialog")
            .action,
        AppErrorAction::RetryGraphics,
        "the dialog must offer the graphics retry"
    );

    inject_gpu_error(&state.device, "second gpu error");
    assert!(
        !app.active_context()
            .expect("live test scene")
            .poll_gpu_errors(),
        "a GPU error polled while an error dialog is open must be deferred, not consumed"
    );
    assert!(
        app.ui.app_error.is_some(),
        "the open dialog must survive the second GPU error"
    );

    app.workspace
        .commands
        .push_back(WorkspaceCommand::RetryGraphics);
    app.apply_workspace_commands(&ctx);
    assert!(
        app.workspace.commands.is_empty(),
        "the queued retry must be consumed while the error dialog is open"
    );
    let expected_status = app.ui.locale.tr(message_id!("gpu-retry-status"));
    assert_eq!(
        app.scene_context(key)
            .expect("live test scene")
            .scene_ui
            .status_message
            .as_deref(),
        Some(expected_status.as_str()),
        "RetryGraphics must run even while a dialog owns the keyboard"
    );

    app.ui.app_error = None;
    assert!(
        app.active_context()
            .expect("live test scene")
            .poll_gpu_errors(),
        "the deferred second GPU error must surface once the dialog is gone"
    );
    assert!(
        app.ui.app_error.is_some(),
        "the deferred error must open its own recovery dialog"
    );
}
