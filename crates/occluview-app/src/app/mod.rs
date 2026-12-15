//! Application root: `OccluViewApp`, the per-frame `eframe::App` hooks, the
//! borrowed `SceneContext` that scene operations receive, and the per-area
//! submodules (workspace, scene, render, sculpt, mesh edit, contact, align,
//! settings). Child modules reach the shared imports below through `super`.

use std::time::Duration;

#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::time::Instant;

use eframe::egui;
use occluview_core::Scene;

use super::cut::cut_tool::CutTool;
use super::layer_actions::LayerContextAction;
#[cfg(test)]
use super::layer_actions::LayerContextRequest;
use super::layers_overlay::{self, LayerOverlayChanges};
use super::live_viewport;
use super::mesh_editor::overlay;
use super::scene_loading::{
    combine_loaded_scene, load_status_message, LoadQueueCameraReset, SceneLoadMode,
};
#[cfg(test)]
use super::viewer::home_camera_for_scene;
use super::viewer::pick_scene_hit;

/// File extensions offered by the open dialog.
const OPEN_DIALOG_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;

/// How long an incoming open keeps the window on top and requests attention.
const FOREGROUND_PULSE_DURATION: Duration = Duration::from_millis(250);

/// Idle repaint interval on non-Windows so pending open requests are drained.
#[cfg(not(windows))]
const NON_WINDOWS_OPEN_REQUEST_REPAINT_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(test)]
mod accessibility_tests;

mod align;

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

mod bridge_split;

mod contact;

mod cut_view;

mod dialogs;

mod disc_frame;

mod guard_dialog;

mod help;

mod information_dialog;

#[cfg(test)]
mod input_ownership_tests;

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

mod wheel_input;

pub(crate) mod workspace;

use app_layer_edits::apply_layer_context_action_with_status;
use load_errors::{load_error_dialog, load_failure_summary};
pub(crate) use state::OccluViewApp;
use state::SceneContext;
use state_document::MeshSelectionDrag;
pub(crate) use state_platform::StartupHandles;
use state_ui::{AppErrorAction, AppErrorDialog, PendingReplaceOpen};
