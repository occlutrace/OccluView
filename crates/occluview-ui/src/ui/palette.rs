//! Named palette presets for layer tints and overlay colors.

use egui;

/// Channel count of an RGBA color (red, green, blue, alpha).
pub const RGBA_CHANNELS: usize = 4;

/// Index of the alpha byte in an RGBA color.
pub const RGBA_ALPHA_INDEX: usize = 3;

/// Full byte value of an opaque channel or alpha.
pub const OPAQUE_ALPHA: u8 = 255;

/// Full-scale float value of an 8-bit color channel.
pub const CHANNEL_MAX_F32: f32 = 255.0;

/// Opaque white as RGBA bytes.
pub const WHITE_RGBA: [u8; RGBA_CHANNELS] = [255, 255, 255, 255];

/// Dark fill behind Align Scans pair markers.
pub const ALIGN_MARKER_FILL_DARK: egui::Color32 = egui::Color32::from_rgb(44, 49, 58);

/// Light fill behind Align Scans pair markers.
pub const ALIGN_MARKER_FILL_LIGHT: egui::Color32 = egui::Color32::from_rgb(246, 247, 249);

/// Ink of the Align Scans exclusion brush when erasing marks.
pub const ALIGN_BRUSH_ERASE: egui::Color32 = egui::Color32::from_rgb(196, 82, 72);

/// Ink of the Align Scans exclusion brush when painting marks.
pub const ALIGN_BRUSH_ADD: egui::Color32 = egui::Color32::from_rgb(72, 158, 108);

/// Translucent white halo behind measurement segments and hairlines.
pub const MEASURE_HALO: egui::Color32 =
    egui::Color32::from_rgba_unmultiplied_const(255, 255, 255, 170);

/// Translucent slate fill at the cut disc centre.
pub const CUT_DISC_CENTER_FILL: egui::Color32 =
    egui::Color32::from_rgba_unmultiplied_const(15, 23, 42, 51);

/// Premultiplied halo behind cut contours and the disc rim.
pub const CUT_OVERLAY_HALO: egui::Color32 =
    egui::Color32::from_rgba_unmultiplied_const(214, 219, 224, 168);

/// Slate ink for cut contours, the disc rim, and knob centres.
pub const CUT_OVERLAY_SLATE: egui::Color32 = egui::Color32::from_rgb(15, 23, 42);

/// Premultiplied halo behind the bridge split separator-disc rim.
pub const BRIDGE_SPLIT_DISC_HALO: egui::Color32 =
    egui::Color32::from_rgba_unmultiplied_const(245, 247, 249, 180);

/// Ready-state color of the bridge split separator disc.
pub const BRIDGE_SPLIT_READY: egui::Color32 = egui::Color32::from_rgb(38, 121, 92);

/// Pending-state color of the bridge split separator disc.
pub const BRIDGE_SPLIT_PENDING: egui::Color32 = egui::Color32::from_rgb(177, 116, 24);

/// Following-state color of the bridge split separator disc.
pub const BRIDGE_SPLIT_FOLLOW: egui::Color32 = egui::Color32::from_rgb(49, 96, 165);

/// Shadow drawn under the axis gizmo on a dark viewport.
pub const AXIS_GIZMO_SHADOW_DARK: egui::Color32 = egui::Color32::from_black_alpha(180);

/// Hub fill of the axis gizmo on a dark viewport.
pub const AXIS_GIZMO_HUB_FILL_DARK: egui::Color32 = egui::Color32::from_rgb(226, 232, 240);

/// Hub stroke of the axis gizmo on a dark viewport.
pub const AXIS_GIZMO_HUB_STROKE_DARK: egui::Color32 = egui::Color32::from_rgb(15, 23, 42);

/// Label ink of the axis gizmo on a dark viewport.
pub const AXIS_GIZMO_LABEL_DARK: egui::Color32 = egui::Color32::from_rgb(245, 247, 250);

/// Shadow drawn under the axis gizmo on a light viewport.
pub const AXIS_GIZMO_SHADOW_LIGHT: egui::Color32 = egui::Color32::from_black_alpha(95);

/// Hub fill of the axis gizmo on a light viewport.
pub const AXIS_GIZMO_HUB_FILL_LIGHT: egui::Color32 = egui::Color32::from_rgb(15, 23, 42);

/// Hub stroke of the axis gizmo on a light viewport.
pub const AXIS_GIZMO_HUB_STROKE_LIGHT: egui::Color32 = egui::Color32::from_rgb(248, 250, 252);

/// Label ink of the axis gizmo on a light viewport.
pub const AXIS_GIZMO_LABEL_LIGHT: egui::Color32 = egui::Color32::from_rgb(15, 23, 42);

/// X-axis color of the viewport axis gizmo.
pub const AXIS_GIZMO_X: egui::Color32 = egui::Color32::from_rgb(224, 92, 92);

/// Y-axis color of the viewport axis gizmo.
pub const AXIS_GIZMO_Y: egui::Color32 = egui::Color32::from_rgb(112, 198, 120);

/// Z-axis color of the viewport axis gizmo.
pub const AXIS_GIZMO_Z: egui::Color32 = egui::Color32::from_rgb(96, 150, 234);

/// Model tints: warm neutrals for reading a scan's shading.
pub const LAYER_TINT_PRESETS: [([f32; 4], crate::i18n::MessageId); 10] = [
    (
        occluview_core::DEFAULT_UNTEXTURED_MESH_TINT,
        crate::i18n::message_id!("tint-color-stone-iv"),
    ),
    (
        [0.74, 0.58, 0.32, 1.0],
        crate::i18n::message_id!("tint-color-baked"),
    ),
    (
        [0.92, 0.80, 0.56, 1.0],
        crate::i18n::message_id!("tint-color-plaster"),
    ),
    (
        [0.72, 0.75, 0.68, 1.0],
        crate::i18n::message_id!("tint-color-sage"),
    ),
    (
        [0.82, 0.74, 0.64, 1.0],
        crate::i18n::message_id!("tint-color-wax"),
    ),
    (
        [0.55, 0.65, 0.85, 1.0],
        crate::i18n::message_id!("tint-color-glacier"),
    ),
    (
        [0.85, 0.45, 0.45, 1.0],
        crate::i18n::message_id!("tint-color-coral"),
    ),
    (
        [0.45, 0.75, 0.55, 1.0],
        crate::i18n::message_id!("tint-color-mint"),
    ),
    (
        [0.80, 0.65, 0.85, 1.0],
        crate::i18n::message_id!("tint-color-lilac"),
    ),
    (
        [0.85, 0.75, 0.35, 1.0],
        crate::i18n::message_id!("tint-color-amber"),
    ),
];

/// Overlay tints: saturated colors for telling two scans apart.
pub const LAYER_OVERLAY_TINT_PRESETS: [([f32; 4], crate::i18n::MessageId); 8] = [
    (
        [0.03, 0.15, 0.79, 1.0],
        crate::i18n::message_id!("tint-color-cobalt"),
    ),
    (
        [0.89, 0.24, 0.00, 1.0],
        crate::i18n::message_id!("tint-color-tangerine"),
    ),
    (
        [0.25, 0.11, 0.87, 1.0],
        crate::i18n::message_id!("tint-color-violet"),
    ),
    (
        [0.39, 0.64, 0.01, 1.0],
        crate::i18n::message_id!("tint-color-lime"),
    ),
    (
        [0.01, 0.39, 0.35, 1.0],
        crate::i18n::message_id!("tint-color-teal"),
    ),
    (
        [0.75, 0.05, 0.39, 1.0],
        crate::i18n::message_id!("tint-color-magenta"),
    ),
    (
        [0.72, 0.02, 0.06, 1.0],
        crate::i18n::message_id!("tint-color-crimson"),
    ),
    (
        [0.10, 0.18, 0.28, 1.0],
        crate::i18n::message_id!("tint-color-slate"),
    ),
];

#[cfg(test)]
mod tests;
