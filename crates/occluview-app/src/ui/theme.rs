//! Shared UI tokens for OccluView chrome.

use eframe::egui;

use crate::settings::ThemePreference;

/// Named UI metrics in logical points, shared by the app chrome and overlays.
pub(crate) mod metrics {
    // Shared radii.
    pub(crate) const RADIUS_CELL_PX: f32 = 4.0;
    pub(crate) const RADIUS_CHIP_PX: f32 = 5.0;
    pub(crate) const RADIUS_CONTROL_PX: f32 = 6.0;
    pub(crate) const RADIUS_PANEL_PX: f32 = 10.0;

    // Shared font sizes.
    pub(crate) const FONT_MICRO_PX: f32 = 10.0;
    pub(crate) const FONT_CAPTION_PX: f32 = 10.5;
    pub(crate) const FONT_SMALL_PX: f32 = 11.0;
    pub(crate) const FONT_BODY_PX: f32 = 11.5;
    pub(crate) const FONT_LABEL_PX: f32 = 12.0;
    pub(crate) const FONT_TOOLBAR_PX: f32 = 12.5;
    pub(crate) const FONT_SUBTITLE_PX: f32 = 15.0;
    pub(crate) const FONT_TITLE_PX: f32 = 18.0;
    pub(crate) const FONT_DISPLAY_PX: f32 = 19.0;

    // Shared spacing steps.
    pub(crate) const SPACE_TIGHT_PX: f32 = 2.0;
    pub(crate) const SPACE_SMALL_PX: f32 = 4.0;
    pub(crate) const SPACE_COMPACT_PX: f32 = 5.0;
    pub(crate) const SPACE_MEDIUM_PX: f32 = 6.0;
    pub(crate) const SPACE_LARGE_PX: f32 = 8.0;
    pub(crate) const SPACE_WIDE_PX: f32 = 10.0;

    // Shared button and divider geometry.
    pub(crate) const BUTTON_MIN_WIDTH_PX: f32 = 80.0;
    pub(crate) const BUTTON_HEIGHT_PX: f32 = 32.0;
    pub(crate) const DIVIDER_LINE_WIDTH_PX: f32 = 1.0;
    pub(crate) const DIVIDER_GAP_PX: f32 = 6.0;
    pub(crate) const DIVIDER_WIDTH_PX: f32 = DIVIDER_GAP_PX * 2.0 + DIVIDER_LINE_WIDTH_PX;

    // Toolbar and toggle geometry.
    pub(crate) const TOOLBAR_HEIGHT_PX: f32 = 34.0;
    pub(crate) const TOOLBAR_ITEM_SPACING_PX: f32 = 2.0;
    pub(crate) const TOOLBAR_CHEVRON_WIDTH_PX: f32 = 18.0;
    pub(crate) const TOOLBAR_CHEVRON_HEIGHT_PX: f32 = 22.0;
    pub(crate) const TOOLBAR_CONTROL_GAP_PX: f32 = 4.0;
    pub(crate) const TOOLBAR_DIVIDER_COUNT: f32 = 3.0;
    pub(crate) const TOOLBAR_DIVIDER_WIDTH_PX: f32 = DIVIDER_WIDTH_PX;
    pub(crate) const TOOLBAR_DIVIDER_HEIGHT_PX: f32 = 18.0;
    pub(crate) const TOOLBAR_SPACING_SLOTS: f32 = 14.0;
    pub(crate) const TOOLBAR_TOGGLE_BASE_WIDTH_PX: f32 = 35.0;
    pub(crate) const TOOLBAR_TOGGLE_ACTIVE_EXTRA_WIDTH_PX: f32 = 17.0;
    pub(crate) const TOOLBAR_TOGGLE_COMPACT_WIDTH_PX: f32 = 30.0;
    pub(crate) const TOOLBAR_TOGGLE_HEIGHT_PX: f32 = 22.0;
    pub(crate) const TOOLBAR_TOGGLE_ACTIVE_HEIGHT_PX: f32 = 26.0;
    pub(crate) const TOOLBAR_TOGGLE_ICON_PX: f32 = 15.0;
    pub(crate) const TOOLBAR_TOGGLE_ICON_INSET_PX: f32 = 7.0;
    pub(crate) const TOOLBAR_TOGGLE_ICON_GAP_PX: f32 = 5.0;
    pub(crate) const TOOLBAR_TOGGLE_CLOSE_PX: f32 = 10.0;
    pub(crate) const TOOLBAR_TOGGLE_CLOSE_INSET_PX: f32 = 8.0;

    // Chip geometry.
    pub(crate) const CHIP_HEIGHT_PX: f32 = 26.0;
    pub(crate) const CHIP_ICON_ONLY_PX: f32 = 16.0;
    pub(crate) const CHIP_GLYPH_PX: f32 = 15.0;
    pub(crate) const CHIP_GLYPH_GAP_PX: f32 = 5.0;

    // Layer panel and row geometry.
    pub(crate) const LAYER_ROW_HEIGHT_PX: f32 = 28.0;
    pub(crate) const LAYER_OVERLAY_HEADER_HEIGHT_PX: f32 = 32.0;
    pub(crate) const LAYER_SCENE_FOOTER_HEIGHT_PX: f32 = 40.0;
    pub(crate) const LAYER_SCENE_FOOTER_BUTTON_HEIGHT_PX: f32 = 22.0;
    pub(crate) const LAYER_SCENE_CREATE_WIDTH_PX: f32 = 24.0;
    pub(crate) const LAYER_ROW_GAP_PX: f32 = 8.0;
    pub(crate) const LAYER_ROW_CONTROL_HEIGHT_PX: f32 = 18.0;
    pub(crate) const LAYER_ROW_EYE_WIDTH_PX: f32 = 18.0;
    pub(crate) const LAYER_ROW_SLIDER_WIDTH_PX: f32 = 96.0;
    pub(crate) const LAYER_ROW_TINT_WIDTH_PX: f32 = 18.0;
    pub(crate) const LAYER_ROW_REMOVE_WIDTH_PX: f32 = 18.0;
    pub(crate) const LAYER_ROW_REMOVE_GAP_PX: f32 = 6.0;
    pub(crate) const LAYER_ROW_RADIUS_PX: f32 = 5.0;
    pub(crate) const LAYER_ROW_ACCENT_WIDTH_PX: f32 = 3.0;
    pub(crate) const LAYER_ROW_ACCENT_RADIUS_PX: f32 = 1.5;
    pub(crate) const LAYER_ROW_VERTICAL_INSET_PX: f32 = 2.0;
    pub(crate) const FOCUS_INSET_PX: f32 = 0.5;
    pub(crate) const LAYER_ROW_WARNING_WIDTH_PX: f32 = 18.0;
    pub(crate) const LAYER_OVERLAY_TOP_OFFSET_PX: f32 = 14.0;
    pub(crate) const LAYER_OVERLAY_BOTTOM_RESERVE_PX: f32 = 82.0;
    pub(crate) const LAYER_OVERLAY_FRAME_MARGIN_PX: f32 = 20.0;
    pub(crate) const LAYER_OVERLAY_MIN_WIDTH_PX: f32 = 180.0;
    pub(crate) const LAYER_OVERLAY_WIDTH_MIN_PX: f32 = 280.0;
    pub(crate) const LAYER_OVERLAY_WIDTH_MAX_PX: f32 = 320.0;
    pub(crate) const LAYER_OVERLAY_VIEWPORT_MARGIN_PX: f32 = 28.0;
    pub(crate) const LAYER_OVERLAY_WIDTH_RATIO: f32 = 0.22;
    pub(crate) const CONTEXT_MENU_WIDTH_PX: f32 = 244.0;
    pub(crate) const TINT_PALETTE_WIDTH_PX: f32 = 170.0;
    pub(crate) const TINT_PALETTE_MAX_HEIGHT_PX: f32 = 300.0;
    pub(crate) const TINT_SWATCH_SIZE_PX: f32 = 16.0;
    pub(crate) const TINT_SWATCH_RADIUS_PX: f32 = 3.0;

    // Context-menu row geometry.
    pub(crate) const MENU_ROW_HEIGHT_PX: f32 = 22.0;
    pub(crate) const MENU_PAD_LEFT_PX: f32 = 6.0;
    pub(crate) const MENU_GUTTER_PX: f32 = 18.0;
    pub(crate) const MENU_ICON_PX: f32 = 15.0;
    pub(crate) const MENU_LABEL_GAP_PX: f32 = 8.0;

    // Mesh editor overlay geometry.
    pub(crate) const MESH_EDITOR_CELL_HEIGHT_PX: f32 = 46.0;
    pub(crate) const MESH_EDITOR_TAB_HEIGHT_PX: f32 = 28.0;
    pub(crate) const MESH_EDITOR_TAB_GAP_PX: f32 = 4.0;
    pub(crate) const MESH_EDITOR_CLOSE_WIDTH_PX: f32 = 24.0;
    pub(crate) const MESH_EDITOR_WINDOW_MIN_WIDTH_PX: f32 = 200.0;
    pub(crate) const MESH_EDITOR_WINDOW_MAX_WIDTH_PX: f32 = 320.0;
    pub(crate) const MESH_EDITOR_WINDOW_WIDTH_RATIO: f32 = 0.22;
    pub(crate) const MESH_EDITOR_WINDOW_VIEWPORT_MARGIN_PX: f32 = 28.0;
    pub(crate) const MESH_EDITOR_WINDOW_MIN_VIEWPORT_WIDTH_PX: f32 = 180.0;
    pub(crate) const MESH_EDITOR_WINDOW_INSET_PX: f32 = 16.0;
    pub(crate) const MESH_EDITOR_ESTIMATED_HEIGHT_PX: f32 = 380.0;
    pub(crate) const MESH_EDITOR_BODY_INSET_PX: f32 = 24.0;
    pub(crate) const MESH_EDITOR_STATUS_ICON_PX: f32 = 13.0;
    pub(crate) const MESH_EDITOR_ICON_CAPTION_HEIGHT_PX: f32 = 22.0;
    pub(crate) const MESH_EDITOR_ICON_MIN_PX: f32 = 14.0;
    pub(crate) const MESH_EDITOR_ICON_MAX_PX: f32 = 24.0;
    pub(crate) const MESH_EDITOR_ICON_INSET_PX: f32 = 4.0;
    pub(crate) const MESH_EDITOR_ICON_PADDING_PX: f32 = 8.0;
    pub(crate) const MESH_EDITOR_HISTORY_BUTTON_WIDTH_PX: f32 = 42.0;
    pub(crate) const MESH_EDITOR_COMMIT_MIN_WIDTH_PX: f32 = 48.0;
    pub(crate) const MESH_EDITOR_LIMIT_CELL_WIDTH_PX: f32 = 92.0;
    pub(crate) const MESH_EDITOR_LIMIT_MIN_CELL_WIDTH_PX: f32 = 56.0;
    pub(crate) const MESH_EDITOR_MIN_CELL_WIDTH_PX: f32 = 24.0;

    // Dialog and repair report geometry.
    pub(crate) const DIALOG_HEADER_ICON_PX: f32 = 22.0;
    pub(crate) const DIALOG_VIEWPORT_MARGIN_PX: f32 = 16.0;
    pub(crate) const REPAIR_GUTTER_ICON_PX: f32 = 16.0;

    // Focus ring stroke.
    pub(crate) const FOCUS_STROKE_PX: f32 = 1.2;

    // Status overlay geometry.
    pub(crate) const STATUS_HEIGHT_PX: f32 = 22.0;
    pub(crate) const STATUS_BOTTOM_OFFSET_PX: f32 = 44.0;
    pub(crate) const STATUS_MAX_WIDTH_PX: f32 = 360.0;
    pub(crate) const STATUS_SIDE_MARGIN_PX: f32 = 14.0;
    pub(crate) const STATUS_VIEWPORT_MARGIN_PX: f32 = 28.0;
}

/// Color tokens for the light or dark chrome theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ThemeTokens {
    dark: bool,
}

impl ThemeTokens {
    pub(crate) fn from_context(ctx: &egui::Context) -> Self {
        Self {
            dark: ctx.global_style().visuals.dark_mode,
        }
    }

    pub(crate) fn from_ui(ui: &egui::Ui) -> Self {
        Self::from_context(ui.ctx())
    }

    pub(crate) fn from_painter(painter: &egui::Painter) -> Self {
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

    pub(crate) fn accent(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(54, 60, 68),
            egui::Color32::from_rgb(150, 164, 182),
        )
    }

    pub(crate) fn on_accent(self) -> egui::Color32 {
        self.pick(egui::Color32::WHITE, egui::Color32::from_rgb(20, 22, 26))
    }

    pub(crate) fn is_dark(self) -> bool {
        self.dark
    }

    pub(crate) fn text(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(26, 32, 44),
            egui::Color32::from_rgb(226, 230, 236),
        )
    }

    pub(crate) fn text_weak(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(90, 98, 110),
            egui::Color32::from_rgb(168, 176, 188),
        )
    }

    pub(crate) fn text_muted(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(100, 116, 139),
            egui::Color32::from_rgb(136, 146, 160),
        )
    }

    pub(crate) fn danger(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(198, 64, 48),
            egui::Color32::from_rgb(240, 112, 94),
        )
    }

    pub(crate) fn warning(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(181, 106, 0),
            egui::Color32::from_rgb(232, 178, 86),
        )
    }

    pub(crate) fn toolbar_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgb(247, 248, 250),
            egui::Color32::from_rgb(26, 29, 34),
        )
    }

    pub(crate) fn panel_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(248, 250, 252, 255),
            egui::Color32::from_rgba_unmultiplied(30, 33, 39, 255),
        )
    }

    pub(crate) fn panel_stroke(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(26, 32, 44, 46),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 42),
        )
    }

    pub(crate) fn hairline(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(26, 32, 44, 30),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 28),
        )
    }

    pub(crate) fn row_hover_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(54, 60, 68, 18),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 22),
        )
    }

    pub(crate) fn row_active_fill(self) -> egui::Color32 {
        self.pick(
            egui::Color32::from_rgba_unmultiplied(54, 60, 68, 34),
            egui::Color32::from_rgba_unmultiplied(226, 232, 240, 44),
        )
    }
}

/// Ink for overlays on the 3D render, chosen by the viewport background.
pub(crate) fn viewport_ink(viewport_is_dark: bool) -> egui::Color32 {
    if viewport_is_dark {
        egui::Color32::from_rgb(236, 240, 246)
    } else {
        egui::Color32::from_rgb(15, 23, 42)
    }
}

/// Halo stroke color behind viewport overlay ink, chosen by the viewport background.
pub(crate) fn viewport_ink_halo(viewport_is_dark: bool) -> egui::Color32 {
    if viewport_is_dark {
        egui::Color32::from_rgba_unmultiplied(16, 19, 24, 200)
    } else {
        egui::Color32::from_rgba_unmultiplied(248, 250, 252, 190)
    }
}

/// Corner radius, in points, of primary buttons and link rows.
pub(crate) const RADIUS_CONTROL: f32 = metrics::RADIUS_CONTROL_PX;

const RADIUS_PANEL: f32 = metrics::RADIUS_PANEL_PX;

pub(crate) fn panel_shadow() -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: egui::Color32::from_black_alpha(40),
    }
}

pub(crate) fn overlay_frame(theme: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.panel_fill())
        .stroke(egui::Stroke::new(1.0_f32, theme.panel_stroke()))
        .shadow(panel_shadow())
        .corner_radius(RADIUS_PANEL)
        .inner_margin(egui::Margin::symmetric(10, 8))
}

/// Opaque frame for dialogs and tool windows; scene colors must not tint text.
pub(super) fn window_frame(theme: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.pick(egui::Color32::WHITE, egui::Color32::from_rgb(30, 33, 39)))
        .stroke(egui::Stroke::new(1.0, theme.panel_stroke()))
        .shadow(panel_shadow())
        .corner_radius(RADIUS_PANEL)
        .inner_margin(egui::Margin::same(12))
}

/// Native egui title bar retains its drag, focus and close-button behavior.
pub(crate) fn window<'a>(
    theme: ThemeTokens,
    title: impl egui::IntoAtoms<'a>,
    width: f32,
) -> egui::Window<'a> {
    egui::Window::new(title)
        .auto_sized()
        .default_width(width)
        .min_width(width)
        .max_width(width)
        .frame(window_frame(theme))
        .title_frame(
            egui::Frame::NONE
                .fill(theme.toolbar_fill())
                .corner_radius(RADIUS_PANEL)
                .inner_margin(egui::Margin::symmetric(12, 9)),
        )
        .collapsible(false)
        .resizable(false)
}

/// Scroll only when the tool body exceeds the available viewport height.
pub(crate) fn window_contents<T>(
    ui: &mut egui::Ui,
    viewport_height: f32,
    contents: impl FnOnce(&mut egui::Ui) -> T,
) -> T {
    egui::ScrollArea::vertical()
        .id_salt("window-body")
        .max_height((viewport_height - 80.0).max(40.0))
        .auto_shrink([false, true])
        .show(ui, contents)
        .inner
}

pub(crate) fn dialog_header(ui: &mut egui::Ui, title: &str, icon: crate::ui::icons::AppIcon) {
    let theme = ThemeTokens::from_ui(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            egui::Vec2::splat(metrics::DIALOG_HEADER_ICON_PX),
            egui::Sense::hover(),
        );
        crate::ui::icons::paint(ui.painter(), rect, icon, theme.text());
        ui.add(
            egui::Label::new(
                egui::RichText::new(title)
                    .strong()
                    .size(metrics::FONT_TITLE_PX)
                    .color(theme.text()),
            )
            .wrap(),
        );
    });
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);
}

pub(crate) fn primary_button(theme: ThemeTokens, label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).strong().color(theme.on_accent()))
        .fill(theme.accent())
        .corner_radius(RADIUS_CONTROL)
        .min_size(egui::vec2(
            metrics::BUTTON_MIN_WIDTH_PX,
            metrics::BUTTON_HEIGHT_PX,
        ))
}

pub(crate) fn vertical_divider(ui: &mut egui::Ui, height: f32) {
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
pub(crate) const TOOLBAR_HEIGHT_PX: f32 = metrics::TOOLBAR_HEIGHT_PX;

/// Build egui visuals for `theme` with the viewer palette and corner geometry.
pub(crate) fn viewer_visuals(theme: ThemePreference) -> egui::Visuals {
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
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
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

    visuals.widgets.active.weak_bg_fill = accent;
    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, accent);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, tokens.on_accent());
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(4);

    visuals.widgets.open.weak_bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.open.bg_fill = accent.gamma_multiply(0.12);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, tokens.hairline());
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, tokens.text());

    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_frame_keeps_the_established_panel_geometry() {
        let ctx = egui::Context::default();
        let frame = overlay_frame(ThemeTokens::from_context(&ctx));

        assert_eq!(frame.corner_radius, egui::CornerRadius::same(10));
        assert_eq!(frame.inner_margin, egui::Margin::symmetric(10, 8));
        assert_eq!(frame.shadow.offset, [0, 4]);
        assert_eq!(frame.shadow.blur, 16);
        assert_eq!(frame.shadow.spread, 0);
        assert!((frame.stroke.width - 1.0).abs() < f32::EPSILON);
        assert_eq!(
            frame.stroke.color,
            ThemeTokens::from_context(&ctx).panel_stroke()
        );
    }

    #[test]
    fn tokens_follow_their_own_context_when_themes_are_interleaved() {
        let light = egui::Context::default();
        let dark = egui::Context::default();
        light.set_visuals(egui::Visuals::light());
        dark.set_visuals(egui::Visuals::dark());

        let light_text = ThemeTokens::from_context(&light).text();
        let light_fill = ThemeTokens::from_context(&light).panel_fill();
        let dark_text = ThemeTokens::from_context(&dark).text();
        let dark_fill = ThemeTokens::from_context(&dark).panel_fill();

        assert_ne!(light_text, dark_text);
        assert_ne!(light_fill, dark_fill);
        assert_eq!(ThemeTokens::from_context(&light).text(), light_text);
        assert_eq!(ThemeTokens::from_context(&dark).panel_fill(), dark_fill);
    }

    #[test]
    fn viewer_visuals_keep_the_established_corner_and_shadow_geometry() {
        let visuals = viewer_visuals(ThemePreference::Light);

        assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
        assert_eq!(visuals.menu_corner_radius, egui::CornerRadius::same(8));
        assert_eq!(visuals.popup_shadow.offset, [0, 3]);
        assert_eq!(visuals.popup_shadow.blur, 12);
        assert_eq!(visuals.popup_shadow.spread, 0);
        for widget in [
            visuals.widgets.inactive,
            visuals.widgets.hovered,
            visuals.widgets.active,
        ] {
            assert_eq!(widget.corner_radius, egui::CornerRadius::same(4));
        }
    }

    #[test]
    fn dark_theme_keeps_the_same_geometry_with_dark_surfaces() {
        let visuals = viewer_visuals(ThemePreference::Dark);

        assert_eq!(visuals.window_corner_radius, egui::CornerRadius::same(10));
        assert_eq!(visuals.popup_shadow.blur, 12);
        assert_ne!(
            visuals.widgets.inactive.weak_bg_fill,
            egui::Color32::from_rgb(236, 239, 243),
            "dark theme must not keep the light resting fill"
        );
    }
}
