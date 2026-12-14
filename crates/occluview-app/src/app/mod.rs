//! Application root: `OccluViewApp`, the per-frame `eframe::App` hooks, the
//! borrowed `SceneContext` that scene operations receive, and the per-area
//! submodules (workspace, scene, render, sculpt, mesh edit, contact, align,
//! settings). Shared helpers and types are re-exported below for child modules
//! that reach them through `super`.

use super::cut::cut_tool::CutTool;
use super::edit_mode::{EditModeCommand, EditModeController, ScreenPolygonSelectionRequest};
use super::layer_actions::{self, LayerContextAction, LayerContextApply, LayerContextRequest};
use super::layers_overlay::{self, LayerOverlayChanges};
use super::live_viewport;
use super::mesh_editor::overlay::{self, MeshEditorAction};
use super::scene_loading::{
    LoadQueueCameraReset, SceneLoadMode, combine_loaded_scene, load_status_message,
};
use super::viewer::{
    AxisGizmoInput, build_proj_matrix, build_view_matrix, camera_studio_light_dir,
    desired_render_extent_px, home_camera_for_scene, orbit_delta_from_drag, paint_axis_gizmo,
    pick_scene_hit, pick_scene_point, render_extent_change_requires_rerender,
    viewport_orbit_drag_active, viewport_pan_drag_active, zoom_factor_from_scroll,
};
use super::{Context, PathBuf, Result};
#[cfg(test)]
use crate::scene_loading::{PendingSceneLoad, SceneLoadRequest};
use crate::ui::app_chrome::viewer_visuals;
use crate::ui::scale_bar::ScaleBar;
use anyhow::Error;
use eframe::egui;
use glam::Mat4;
use occluview_core::{Camera, Scene, SceneMesh};
use occluview_render::{
    GpuCamera, GpuMeshUniform, Offscreen, PreparedSceneSource, ThumbnailSpec, ViewportSpec,
};
use std::sync::Arc;
#[cfg(test)]
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// File extensions offered by the open dialog.
const OPEN_DIALOG_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;
/// How long an incoming open keeps the window on top and requests attention.
const FOREGROUND_PULSE_DURATION: Duration = Duration::from_millis(250);
/// Idle repaint interval on non-Windows so pending open requests are drained.
#[cfg(not(windows))]
const LINUX_OPEN_REQUEST_REPAINT_INTERVAL: Duration = Duration::from_millis(50);

pub(crate) mod align;
#[cfg(test)]
mod app_accessibility_tests;
mod app_bridge_split;
#[cfg(test)]
mod app_guard_dialog_tests;
mod app_input;
#[cfg(test)]
mod app_input_ownership_tests;
pub(crate) mod app_layer_edits;
mod app_measure;
#[cfg(test)]
mod app_provenance_tests;
mod app_recent_popup;
mod app_ruler_options;
mod app_scale_bar;
#[cfg(test)]
mod app_test_support;
mod app_third_party;
#[cfg(test)]
mod app_toolbar_tests;
mod app_viewport;
#[cfg(test)]
mod app_wheel_routing_tests;
mod app_workspace_commands;
#[cfg(test)]
mod app_workspace_ui_tests;
mod contact;
mod cut_view;
mod dialogs;
mod disc_frame;
mod guard_dialog;
mod help;
mod information_dialog;
mod layer_export;
mod layer_interaction;
mod load_errors;
mod loading;
#[cfg(test)]
mod loading_tests;
mod mesh_edit;
mod open_dialogs;
mod render;
mod scene;
mod sculpt;
mod selection_overlay;
mod settings;
mod state;
mod state_document;
mod state_persistence;
mod state_platform;
mod state_render;
mod state_tool;
mod state_ui;
mod toolbar;
mod viewport_overlays;
pub(crate) mod workspace;

// Imports that child modules reach through `super`.
use app_layer_edits::{
    apply_last_mesh_edit_redo_with_status, apply_last_mesh_edit_undo_with_status,
    apply_layer_context_action_with_status,
    apply_visible_selected_face_mesh_edit_action_with_limit,
};
use load_errors::{load_error_dialog, load_failure_summary};
use app_scale_bar::paint_scale_bar;
pub(crate) use state::{OccluViewApp, SceneContext};
use state_document::MeshSelectionDrag;
pub(crate) use state_platform::StartupHandles;
use state_render::RenderedFrame;
use state_ui::{AppErrorAction, AppErrorDialog, PendingReplaceOpen};
