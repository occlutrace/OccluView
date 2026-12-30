//! Shared UI tokens for OccluView chrome.

use egui;

use crate::settings::ThemePreference;

mod focus;
pub use focus::{RingedButton, SURFACE_SENSE, paint_disclosure_icon, ring_window_title};

mod controls;
mod floating;
pub use controls::{
    ButtonKind, CheckboxRowResponse, CheckboxRowSpec, EditableSliderRow, MENU_HOVER_FILL_OPACITY,
    Segment, SliderChange, SliderRow, SliderTrack, button_width, checkbox_row, disclosure,
    editable_slider_row,
    menu_frame, menu_gap, menu_item, picture_choice, primary_action_button, primary_icon_button,
    quiet_button, quiet_icon_button, section, segment_cell, segmented, segmented_measure,
    segmented_row, short_label, slider_row, slider_track, toggle_cell, window_button,
    window_button_sized,
};
pub use floating::{FloatingWindow, TitleBar, close_cross, style_window_body, title_bar};

/// Named UI metrics in logical points, shared by the app chrome and overlays.
pub mod metrics {
    /// Height of the band at the top of a tool window that holds its title bar, in points.
    pub const WINDOW_TITLE_BAND_PX: f32 = 28.0;

    // Shared radii.
    /// Corner radius of a grid cell, in points.
    pub const RADIUS_CELL_PX: f32 = 4.0;
    /// Corner radius of a chip, in points.
    pub const RADIUS_CHIP_PX: f32 = 5.0;
    /// Corner radius of a standard control, in points.
    pub const RADIUS_CONTROL_PX: f32 = 5.0;
    /// Corner radius of a panel, in points.
    pub const RADIUS_PANEL_PX: f32 = 10.0;
    /// Corner radius of a floating surface, in points.
    pub const RADIUS_FLOATING_PX: f32 = 8.0;

    // Shared floating-window style.
    /// Inner padding of a floating window body, in points.
    pub const WINDOW_PADDING_PX: f32 = 10.0;
    /// Vertical gap between rows in a floating window body, in points.
    pub const WINDOW_ROW_GAP_PX: f32 = 6.0;
    /// Vertical gap between groups in a floating window body, in points.
    pub const WINDOW_GROUP_GAP_PX: f32 = 10.0;
    /// Height of a standard control in a floating window, in points.
    pub const WINDOW_CONTROL_HEIGHT_PX: f32 = 26.0;
    /// Height of a segmented choice row, in points.
    pub const SEGMENT_HEIGHT_PX: f32 = 26.0;
    /// Height of a picture-over-word choice cell, in points.
    pub const PICTURE_CELL_HEIGHT_PX: f32 = 48.0;
    /// Size of the picture in a choice cell, in points.
    pub const PICTURE_ICON_PX: f32 = 24.0;
    /// Height of a slider row, in points.
    pub const SLIDER_ROW_HEIGHT_PX: f32 = 24.0;
    /// Thickness of a slider track, in points.
    pub const SLIDER_TRACK_PX: f32 = 3.0;
    /// Diameter of a slider handle, in points.
    pub const SLIDER_HANDLE_PX: f32 = 12.0;
    /// Size of an icon inside a floating-window control, in points.
    pub const WINDOW_ICON_PX: f32 = 14.0;
    /// Gap between an icon and its word, in points.
    pub const WINDOW_ICON_GAP_PX: f32 = 3.0;
    /// Horizontal padding inside a segment cell, in points.
    pub const SEGMENT_PAD_X_PX: f32 = 1.5;
    /// Side room a control sized by its own word keeps between word and border.
    pub const FITTED_PAD_X_PX: f32 = 8.0;
    /// Horizontal padding inside a quiet button or segment cell, in points.
    pub const WINDOW_CONTROL_PAD_X_PX: f32 = 4.0;
    /// Height of a menu row, in points.
    pub const WINDOW_MENU_ROW_HEIGHT_PX: f32 = 26.0;
    /// Maximum width of a dialog, in points.
    pub const DIALOG_MAX_WIDTH_PX: f32 = 420.0;
    /// Primary body text size in floating windows, in points.
    pub const WINDOW_TEXT_PX: f32 = 13.0;
    /// Secondary body text size in floating windows, in points.
    pub const WINDOW_SECONDARY_PX: f32 = 12.0;

    // Shared font sizes.
    /// Font size of micro text, in points.
    pub const FONT_MICRO_PX: f32 = 10.0;
    /// Font size of captions, in points.
    pub const FONT_CAPTION_PX: f32 = 10.5;
    /// Font size of small text, in points.
    pub const FONT_SMALL_PX: f32 = 11.0;
    /// Font size of body text, in points.
    pub const FONT_BODY_PX: f32 = 11.5;
    /// Font size of labels, in points.
    pub const FONT_LABEL_PX: f32 = 12.0;
    /// Font size of toolbar text, in points.
    pub const FONT_TOOLBAR_PX: f32 = 12.5;
    /// Font size of subtitles, in points.
    pub const FONT_SUBTITLE_PX: f32 = 15.0;
    /// Font size of titles, in points.
    pub const FONT_TITLE_PX: f32 = 18.0;
    /// Font size of display text, in points.
    pub const FONT_DISPLAY_PX: f32 = 19.0;
    /// Inline icon size, in points.
    pub const ICON_STANDARD_PX: f32 = 16.0;

    // Shared spacing scale in ascending logical points.
    /// Extra-extra-small spacing, in points.
    pub const SPACE_2XS: f32 = 2.0;
    /// Extra-small spacing, in points.
    pub const SPACE_XS: f32 = 4.0;
    /// Small spacing, in points.
    pub const SPACE_S: f32 = 6.0;
    /// Medium spacing, in points.
    pub const SPACE_M: f32 = 8.0;
    /// Large spacing, in points.
    pub const SPACE_L: f32 = 12.0;
    /// Extra-large spacing, in points.
    pub const SPACE_XL: f32 = 16.0;
    /// Extra-extra-large spacing, in points.
    pub const SPACE_2XL: f32 = 24.0;
    /// Largest spacing step, in points.
    pub const SPACE_3XL: f32 = 40.0;

    /// Small corner and marker radii.
    pub const RADIUS_MARKER_PX: f32 = 1.5;
    /// Corner radius of small elements, in points.
    pub const RADIUS_SMALL_PX: f32 = 3.0;

    /// Compact row and window metrics.
    pub const ROW_HEIGHT_COMPACT_PX: f32 = 28.0;

    // Shared button and divider geometry.
    /// Minimum width of a standard button, in points.
    pub const BUTTON_MIN_WIDTH_PX: f32 = 80.0;
    /// Height of a standard button, in points.
    pub const BUTTON_HEIGHT_PX: f32 = 32.0;
    /// Stroke width of a divider line, in points.
    pub const DIVIDER_LINE_WIDTH_PX: f32 = 1.0;
    /// Gap on each side of a divider line, in points.
    pub const DIVIDER_GAP_PX: f32 = 6.0;
    /// Total width of a divider including its gaps, in points.
    pub const DIVIDER_WIDTH_PX: f32 = DIVIDER_GAP_PX * 2.0 + DIVIDER_LINE_WIDTH_PX;

    // Toolbar and toggle geometry.
    /// Height of the toolbar band, in points.
    pub const TOOLBAR_HEIGHT_PX: f32 = 34.0;
    /// Spacing between toolbar items, in points.
    pub const TOOLBAR_ITEM_SPACING_PX: f32 = 2.0;
    /// Width of a toolbar chevron button, in points.
    pub const TOOLBAR_CHEVRON_WIDTH_PX: f32 = 18.0;
    /// Height of a toolbar chevron button, in points.
    pub const TOOLBAR_CHEVRON_HEIGHT_PX: f32 = 22.0;
    /// Gap around toolbar controls, in points.
    pub const TOOLBAR_CONTROL_GAP_PX: f32 = 4.0;
    /// Number of dividers in the toolbar layout.
    pub const TOOLBAR_DIVIDER_COUNT: f32 = 3.0;
    /// Width reserved for one toolbar divider, in points.
    pub const TOOLBAR_DIVIDER_WIDTH_PX: f32 = DIVIDER_WIDTH_PX;
    /// Height of a toolbar divider line, in points.
    pub const TOOLBAR_DIVIDER_HEIGHT_PX: f32 = 18.0;
    /// Number of spacing slots in the toolbar layout.
    pub const TOOLBAR_SPACING_SLOTS: f32 = 14.0;
    /// Base width of a toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_BASE_WIDTH_PX: f32 = 35.0;
    /// Extra width added to an active toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_ACTIVE_EXTRA_WIDTH_PX: f32 = 17.0;
    /// Width of a compact toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_COMPACT_WIDTH_PX: f32 = 30.0;
    /// Height of a toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_HEIGHT_PX: f32 = 22.0;
    /// Height of an active toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_ACTIVE_HEIGHT_PX: f32 = 26.0;
    /// Icon size inside a toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_ICON_PX: f32 = 15.0;
    /// Inset of the toolbar toggle icon from the left edge, in points.
    pub const TOOLBAR_TOGGLE_ICON_INSET_PX: f32 = 7.0;
    /// Gap between the toolbar toggle icon and its label, in points.
    pub const TOOLBAR_TOGGLE_ICON_GAP_PX: f32 = 5.0;
    /// Size of the close glyph inside a toolbar toggle, in points.
    pub const TOOLBAR_TOGGLE_CLOSE_PX: f32 = 10.0;
    /// Inset of the close glyph from the right edge, in points.
    pub const TOOLBAR_TOGGLE_CLOSE_INSET_PX: f32 = 8.0;

    // Chip geometry.
    /// Height of a chip control, in points.
    pub const CHIP_HEIGHT_PX: f32 = 26.0;
    /// Icon size of an icon-only chip, in points.
    pub const CHIP_ICON_ONLY_PX: f32 = 16.0;
    /// Icon size beside a chip label, in points.
    pub const CHIP_GLYPH_PX: f32 = 15.0;
    /// Gap between a chip icon and its label, in points.
    pub const CHIP_GLYPH_GAP_PX: f32 = 5.0;

    // Layer panel and row geometry.
    /// Height of a layer row, in points.
    pub const LAYER_ROW_HEIGHT_PX: f32 = 28.0;
    /// Height of the layer overlay header, in points.
    pub const LAYER_OVERLAY_HEADER_HEIGHT_PX: f32 = 32.0;
    /// Height of the scene footer in the layer overlay, in points.
    pub const LAYER_SCENE_FOOTER_HEIGHT_PX: f32 = 40.0;
    /// Height of a scene footer button, in points.
    pub const LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX: f32 = 22.0;
    /// Width of the scene create button, in points.
    pub const LAYER_SCENE_CREATE_WIDTH_PX: f32 = 24.0;
    /// Gap between layer rows, in points.
    pub const LAYER_ROW_GAP_PX: f32 = 8.0;
    /// Height of controls inside a layer row, in points.
    pub const LAYER_ROW_CONTROL_HEIGHT_PX: f32 = 18.0;
    /// Width of the visibility toggle in a layer row, in points.
    pub const LAYER_ROW_EYE_WIDTH_PX: f32 = 18.0;
    /// Width of the opacity slider in a layer row, in points.
    pub const LAYER_ROW_SLIDER_WIDTH_PX: f32 = 72.0;
    /// Width of the tint control in a layer row, in points.
    pub const LAYER_ROW_TINT_WIDTH_PX: f32 = 18.0;
    /// Width of the remove button in a layer row, in points.
    pub const LAYER_ROW_REMOVE_WIDTH_PX: f32 = 18.0;
    /// Gap before the remove button in a layer row, in points.
    pub const LAYER_ROW_REMOVE_GAP_PX: f32 = 6.0;
    /// Corner radius of a layer row, in points.
    pub const LAYER_ROW_RADIUS_PX: f32 = 5.0;
    /// Width of the active accent stripe on a layer row, in points.
    pub const LAYER_ROW_ACCENT_WIDTH_PX: f32 = 3.0;
    /// Corner radius of the layer row accent stripe, in points.
    pub const LAYER_ROW_ACCENT_RADIUS_PX: f32 = 1.5;
    /// Vertical inset of layer row content, in points.
    pub const LAYER_ROW_VERTICAL_INSET_PX: f32 = 2.0;
    /// Inset of the focus ring around a control, in points.
    pub const FOCUS_INSET_PX: f32 = 0.5;
    /// Width reserved for a warning icon in a layer row, in points.
    pub const LAYER_ROW_WARNING_WIDTH_PX: f32 = 18.0;
    /// Top offset of the layer overlay from the viewport, in points.
    pub const LAYER_OVERLAY_TOP_OFFSET_PX: f32 = 14.0;
    /// Bottom space reserved for the status row below the layer overlay, in points.
    pub const LAYER_OVERLAY_BOTTOM_RESERVE_PX: f32 = 52.0;
    /// Minimum width of the layer overlay, in points.
    pub const LAYER_OVERLAY_MIN_WIDTH_PX: f32 = 180.0;
    /// Lower bound for the proportional layer overlay width, in points.
    pub const LAYER_OVERLAY_WIDTH_MIN_PX: f32 = 280.0;
    /// Upper bound for the proportional layer overlay width, in points.
    pub const LAYER_OVERLAY_WIDTH_MAX_PX: f32 = 320.0;
    /// Viewport margin kept around the layer overlay, in points.
    pub const LAYER_OVERLAY_VIEWPORT_MARGIN_PX: f32 = 28.0;
    /// Layer overlay width as a fraction of the viewport width.
    pub const LAYER_OVERLAY_WIDTH_RATIO: f32 = 0.22;
    /// Width of the tint palette, in points.
    pub const TINT_PALETTE_WIDTH_PX: f32 = 170.0;
    /// Maximum height of the tint palette, in points.
    pub const TINT_PALETTE_MAX_HEIGHT_PX: f32 = 300.0;
    /// Size of a tint swatch, in points.
    pub const TINT_SWATCH_SIZE_PX: f32 = 16.0;
    /// Corner radius of a tint swatch, in points.
    pub const TINT_SWATCH_RADIUS_PX: f32 = 3.0;

    // Context-menu row geometry.
    /// Height of a context menu row, in points.
    pub const MENU_ROW_HEIGHT_PX: f32 = 26.0;
    /// Left padding inside a context menu, in points.
    pub const MENU_PAD_LEFT_PX: f32 = 6.0;
    /// Width of the icon gutter in a context menu, in points.
    pub const MENU_GUTTER_PX: f32 = 18.0;
    /// Icon size in a context menu row, in points.
    pub const MENU_ICON_PX: f32 = 15.0;
    /// Gap between a menu icon and its label, in points.
    pub const MENU_LABEL_GAP_PX: f32 = 8.0;

    // Mesh editor overlay geometry.
    /// Height of a mesh editor tool cell, in points.
    pub const MESH_EDITOR_CELL_HEIGHT_PX: f32 = 46.0;
    /// Height of a mesh editor tab, in points.
    pub const MESH_EDITOR_TAB_HEIGHT_PX: f32 = 28.0;
    /// Gap between mesh editor tabs, in points.
    pub const MESH_EDITOR_TAB_GAP_PX: f32 = 4.0;
    /// Width of the mesh editor close button, in points.
    pub const MESH_EDITOR_CLOSE_WIDTH_PX: f32 = 24.0;
    /// Minimum width of the mesh editor window, in points.
    pub const MESH_EDITOR_WINDOW_MIN_WIDTH_PX: f32 = 200.0;
    /// Maximum width of the mesh editor window, in points.
    pub const MESH_EDITOR_WINDOW_MAX_WIDTH_PX: f32 = 320.0;
    /// Mesh editor window width as a fraction of the viewport width.
    pub const MESH_EDITOR_WINDOW_WIDTH_RATIO: f32 = 0.22;
    /// Viewport margin kept around the mesh editor window, in points.
    pub const MESH_EDITOR_WINDOW_VIEWPORT_MARGIN_PX: f32 = 28.0;
    /// Minimum viewport width for the mesh editor window, in points.
    pub const MESH_EDITOR_WINDOW_MIN_VIEWPORT_WIDTH_PX: f32 = 180.0;
    /// Inset inside the mesh editor window, in points.
    pub const MESH_EDITOR_WINDOW_INSET_PX: f32 = 16.0;
    /// Estimated height of the mesh editor window, in points.
    pub const MESH_EDITOR_ESTIMATED_HEIGHT_PX: f32 = 380.0;
    /// Inset of the mesh editor body content, in points.
    pub const MESH_EDITOR_BODY_INSET_PX: f32 = 24.0;
    /// Icon size in the mesh editor status row, in points.
    pub const MESH_EDITOR_STATUS_ICON_PX: f32 = 13.0;
    /// Height of the icon caption area in the mesh editor, in points.
    pub const MESH_EDITOR_ICON_CAPTION_HEIGHT_PX: f32 = 22.0;
    /// Minimum icon size inside a mesh editor cell, in points.
    pub const MESH_EDITOR_ICON_MIN_PX: f32 = 14.0;
    /// Maximum icon size inside a mesh editor cell, in points.
    pub const MESH_EDITOR_ICON_MAX_PX: f32 = 24.0;
    /// Inset of an icon inside a mesh editor cell, in points.
    pub const MESH_EDITOR_ICON_INSET_PX: f32 = 4.0;
    /// Padding around icons in mesh editor cells, in points.
    pub const MESH_EDITOR_ICON_PADDING_PX: f32 = 8.0;
    /// Width of the undo and redo buttons, in points.
    pub const MESH_EDITOR_HISTORY_BUTTON_WIDTH_PX: f32 = 42.0;
    /// Minimum width of the mesh editor commit button, in points.
    pub const MESH_EDITOR_COMMIT_MIN_WIDTH_PX: f32 = 48.0;
    /// Preferred width of a numeric limit cell, in points.
    pub const MESH_EDITOR_LIMIT_CELL_WIDTH_PX: f32 = 92.0;
    /// Minimum width of a numeric limit cell, in points.
    pub const MESH_EDITOR_LIMIT_MIN_CELL_WIDTH_PX: f32 = 56.0;
    /// Minimum width of a mesh editor tool cell, in points.
    pub const MESH_EDITOR_MIN_CELL_WIDTH_PX: f32 = 24.0;

    // Dialog and repair report geometry.
    /// Icon size in a dialog header, in points.
    pub const DIALOG_HEADER_ICON_PX: f32 = 22.0;
    /// Viewport margin kept around dialogs, in points.
    pub const DIALOG_VIEWPORT_MARGIN_PX: f32 = 16.0;
    /// Icon size in the repair report gutter, in points.
    pub const REPAIR_GUTTER_ICON_PX: f32 = 16.0;

    // Focus ring stroke.
    /// Stroke width of the focus ring, in points.
    pub const FOCUS_STROKE_PX: f32 = 1.2;

    // Status overlay geometry.
    /// Height of the status overlay, in points.
    pub const STATUS_HEIGHT_PX: f32 = 22.0;
    /// Offset of the status overlay from the viewport bottom, in points.
    pub const STATUS_BOTTOM_OFFSET_PX: f32 = 14.0;
    /// Maximum width of the status overlay, in points.
    pub const STATUS_MAX_WIDTH_PX: f32 = 360.0;
    /// Side margin of the status overlay, in points.
    pub const STATUS_SIDE_MARGIN_PX: f32 = 14.0;
    /// Viewport margin kept around the status overlay, in points.
    pub const STATUS_VIEWPORT_MARGIN_PX: f32 = 28.0;
}

/// Color tokens for the light or dark chrome theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeTokens {
    dark: bool,
}

impl ThemeTokens {
    /// Read the active palette from the egui context visuals.
    pub fn from_context(ctx: &egui::Context) -> Self {
        Self {
            dark: ctx.global_style().visuals.dark_mode,
        }
    }

    /// Read the active palette from the UI context.
    pub fn from_ui(ui: &egui::Ui) -> Self {
        Self::from_context(ui.ctx())
    }

    /// Read the active palette from the painter context.
    pub fn from_painter(painter: &egui::Painter) -> Self {
        Self::from_context(painter.ctx())
    }

    fn from_preference(theme: ThemePreference) -> Self {
        Self {
            dark: theme == ThemePreference::Dark,
        }
    }

    fn pick(self, light: egui::Color32, dark: egui::Color32) -> egui::Color32 {
        if self.dark { dark } else { light }
    }

    /// Accent color for active controls and focus.
    pub fn accent(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(54, 60, 68),
            egui::Color32::from_rgb(150, 164, 182),
        )
    }

    /// Text color placed on the accent fill.
    pub fn on_accent(self) -> egui::Color32 {
        self.pick(egui::Color32::WHITE, egui::Color32::from_rgb(20, 22, 26))
    }

    /// Whether the dark theme is active.
    pub fn is_dark(self) -> bool {
        self.dark
    }

    /// Primary text ink.
    pub fn text(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(26, 32, 44),
            egui::Color32::from_rgb(226, 230, 236),
        )
    }

    /// Secondary text ink for hints and captions.
    pub fn text_weak(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(90, 98, 110),
            egui::Color32::from_rgb(168, 176, 188),
        )
    }

    /// Muted text ink for disabled or tertiary content.
    pub fn text_muted(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(94, 108, 130),
            egui::Color32::from_rgb(136, 146, 160),
        )
    }

    /// Destructive action and error ink.
    pub fn danger(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(198, 64, 48),
            egui::Color32::from_rgb(240, 112, 94),
        )
    }

    /// Warning ink for cautionary states.
    pub fn warning(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(158, 90, 0),
            egui::Color32::from_rgb(232, 178, 86),
        )
    }

    /// Background fill of the top toolbar and title bar.
    pub fn toolbar_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(247, 248, 250),
            egui::Color32::from_rgb(26, 29, 34),
        )
    }

    /// Background fill of panels and overlays.
    pub fn panel_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(248, 250, 252, 255),
            egui::Color32::from_rgba_unmultiplied(30, 33, 39, 255),
        )
    }

    /// Border color of panels and windows.
    pub fn panel_stroke(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(26, 32, 44, 46),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 42),
        )
    }

    /// Subtle divider and outline color.
    pub fn hairline(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(26, 32, 44, 30),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 28),
        )
    }

    /// Hover fill for list rows.
    pub fn row_hover_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(54, 60, 68, 18),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 22),
        )
    }

    /// Active fill for selected or pressed list rows.
    pub fn row_active_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(54, 60, 68, 34),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 44),
        )
    }
}

/// Ink for overlays on the 3D render, chosen by the viewport background.
pub fn viewport_ink(viewport_is_dark: bool) -> egui::Color32 {
    if viewport_is_dark {
        egui::Color32::from_rgb(236, 240, 246)
    } else {
        egui::Color32::from_rgb(15, 23, 42)
    }
}

/// Halo stroke color behind viewport overlay ink, chosen by the viewport background.
pub fn viewport_ink_halo(viewport_is_dark: bool) -> egui::Color32 {
    if viewport_is_dark {
        egui::Color32::from_rgba_unmultiplied(16, 19, 24, 200)
    } else {
        egui::Color32::from_rgba_unmultiplied(248, 250, 252, 190)
    }
}

/// Paint the accent focus ring inside `rect` when `response` has focus.
pub fn paint_focus_ring(
    painter: &egui::Painter,
    response: &egui::Response,
    rect: egui::Rect,
    corner_radius: f32,
    accent: egui::Color32,
) {
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            corner_radius,
            egui::Stroke::new(metrics::FOCUS_STROKE_PX, accent),
            egui::StrokeKind::Inside,
        );
    }
}

/// Corner radius, in points, of primary buttons and link rows.
pub const RADIUS_CONTROL: f32 = metrics::RADIUS_CONTROL_PX;

const RADIUS_PANEL: f32 = metrics::RADIUS_PANEL_PX;

/// Soft drop shadow used by panels and dialogs.
pub fn panel_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: egui::Color32::from_black_alpha(40),
    }
}

/// Framed overlay surface with the panel fill, stroke and shadow.
pub fn overlay_frame(theme: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.panel_fill())
        .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
        .shadow(panel_shadow())
        .corner_radius(RADIUS_PANEL)
        .inner_margin(egui::Margin::symmetric(10, 8))
}

/// Opaque frame for dialogs and tool windows; scene colors must not tint text.
pub fn window_frame(theme: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.panel_fill())
        .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
        .shadow(panel_shadow())
        .corner_radius(metrics::RADIUS_FLOATING_PX)
        .inner_margin(egui::Margin::same(0))
}

/// Floating window with the shared title row, drag handle and close cross.
pub fn window<'a>(theme: ThemeTokens, title: impl Into<String>, width: f32) -> FloatingWindow<'a> {
    FloatingWindow::new(theme, title.into(), width)
}

/// Scroll only when the tool body exceeds the available viewport height.
pub fn window_contents<T>(
    ui: &mut egui::Ui,
    viewport_height: f32,
    contents: impl FnOnce(&mut egui::Ui) -> T,
) -> T {
    let chrome =
        metrics::WINDOW_TITLE_BAND_PX + metrics::WINDOW_PADDING_PX * 2.0 + metrics::SPACE_2XL;
    egui::ScrollArea::vertical()
        .id_salt(ui.id().with("window-body"))
        .max_height((viewport_height - chrome).max(40.0))
        .auto_shrink([false, true])
        .show(ui, contents)
        .inner
}

/// Build a filled primary button using the theme accent.
pub fn primary_button(theme: ThemeTokens, label: &str) -> RingedButton<'_> {
    RingedButton::on_accent(
        egui::Button::new(
            egui::RichText::new(label)
                .strong()
                .size(metrics::WINDOW_TEXT_PX)
                .color(theme.on_accent()),
        )
        .fill(theme.accent())
        .corner_radius(RADIUS_CONTROL)
        .min_size(egui::vec2(0.0, metrics::WINDOW_CONTROL_HEIGHT_PX)),
    )
}

/// Draw a vertical divider with its surrounding spacing.
pub fn vertical_divider(ui: &mut egui::Ui, height: f32) {
    let theme = ThemeTokens::from_ui(ui);
    ui.add_space(metrics::DIVIDER_GAP_PX);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(metrics::DIVIDER_LINE_WIDTH_PX, height),
        egui::Sense::hover(),
    );
    ui.painter().vline(
        rect.center().x,
        egui::Rangef::new(rect.top(), rect.bottom()),
        egui::Stroke::new(metrics::DIVIDER_LINE_WIDTH_PX, theme.hairline()),
    );
    ui.add_space(metrics::DIVIDER_GAP_PX);
}

/// Height of the top toolbar band, in pixels.
pub const TOOLBAR_HEIGHT_PX: f32 = metrics::TOOLBAR_HEIGHT_PX;

/// Build egui visuals for `theme` with the viewer palette and corner geometry.
pub fn viewer_visuals(theme: ThemePreference) -> egui::Visuals {
    let tokens = ThemeTokens::from_preference(theme);
    let dark = tokens.is_dark();
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let accent = tokens.accent();
    if dark {
        visuals.window_fill = egui::Color32::from_rgb(24, 27, 32);
        visuals.panel_fill = egui::Color32::from_rgb(28, 31, 37);
        visuals.faint_bg_color = egui::Color32::from_rgb(36, 40, 47);
        visuals.extreme_bg_color = egui::Color32::from_rgb(20, 22, 26);
        visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(36, 40, 47);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(36, 40, 47);
    } else {
        visuals.window_fill = egui::Color32::from_rgb(250, 251, 252);
        visuals.panel_fill = egui::Color32::from_rgb(243, 245, 248);
        visuals.faint_bg_color = egui::Color32::from_rgb(236, 239, 243);
        visuals.extreme_bg_color = egui::Color32::from_rgb(255, 255, 255);
        visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(236, 239, 243);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(236, 239, 243);
    }
    visuals.window_corner_radius = egui::CornerRadius::same(10);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, tokens.panel_stroke());
    visuals.window_shadow = panel_shadow();
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 12,
        spread: 0,
        color: egui::Color32::from_black_alpha(38),
    };
    visuals.selection.bg_fill = accent.gamma_multiply(0.28);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, tokens.text());
    visuals.hyperlink_color = accent;
    // Platform defaults can leave light-theme text white; override with the theme ink.
    visuals.override_text_color = Some(tokens.text());

    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, tokens.text());
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, tokens.hairline());

    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, tokens.hairline());
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, tokens.text());
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(4);

    visuals.widgets.hovered.weak_bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.hovered.bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, accent.gamma_multiply(0.55));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, tokens.text());
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(4);

    // Buttons, selected rows and header frames keep the theme ink (`override_text_color`), so
    // their focused and pressed fill is a tint it stays readable on. `bg_fill` stays solid: check
    // marks, radio dots and slider handles are drawn on it in `on_accent`.
    visuals.widgets.active.weak_bg_fill = accent.gamma_multiply(0.28);
    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(metrics::FOCUS_STROKE_PX, accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, tokens.on_accent());
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(4);

    visuals.widgets.open.weak_bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.open.bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, tokens.hairline());
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, tokens.text());

    visuals
}

#[cfg(test)]
mod tests;
