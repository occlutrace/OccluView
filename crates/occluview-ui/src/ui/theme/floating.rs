//! Shared floating-window chrome: custom 28-high title row, drag and body style.

use egui;

use crate::ui::accessibility;
use crate::ui::icons::{AppIcon, paint};

use super::{ThemeTokens, metrics, paint_focus_ring};

/// Padding inside a button in a window body.
const BODY_BUTTON_PADDING: egui::Vec2 = egui::vec2(6.0, 3.0);
/// Corner radius of controls in a window body.
const BODY_CONTROL_RADIUS_PX: u8 = 5;
/// Margin between the window frame and its body.
const BODY_MARGIN_PX: i8 = 10;
/// A window never narrows below this.
const MIN_WINDOW_WIDTH_PX: f32 = 64.0;
/// Size of the title bar close target, in points.
const CLOSE_TARGET_PX: f32 = 22.0;
/// Right margin of the title bar close target, in points.
const CLOSE_MARGIN_PX: f32 = 3.0;
/// Gap between title and close target, in points.
const CLOSE_TITLE_GAP_PX: f32 = metrics::SPACE_XS;
/// Size of a title bar icon, in points.
const TITLE_ICON_PX: f32 = metrics::SPACE_XL;
/// Gap between a title bar icon and its title, in points.
const TITLE_ICON_GAP_PX: f32 = metrics::SPACE_S;
/// Vertical padding around a wrapped title, in points.
const TITLE_PAD_Y_PX: f32 = metrics::SPACE_M;

/// Content of the shared title row.
pub struct TitleBar<'a> {
    /// Left-aligned semibold title.
    pub title: &'a str,
    /// Optional icon before the title.
    pub icon: Option<AppIcon>,
    /// Accessible name and tooltip of the close cross.
    pub close_label: &'a str,
    /// Whether the close cross accepts input.
    pub close_enabled: bool,
    /// Optional drag id; the title row becomes a focusable drag handle.
    pub drag: Option<egui::Id>,
    /// Optional tooltip of the title or window.
    pub tooltip: Option<&'a str>,
}

fn title_font() -> egui::FontId {
    egui::FontId::proportional(metrics::WINDOW_TEXT_PX)
}

/// Draw the shared 28-high title row; returns whether the close cross was clicked.
pub fn title_bar(ui: &mut egui::Ui, spec: TitleBar<'_>) -> bool {
    let tokens = ThemeTokens::from_ui(ui);
    let available = ui.available_width().max(1.0);
    let close_rect_space = CLOSE_TARGET_PX + CLOSE_MARGIN_PX + CLOSE_TITLE_GAP_PX;
    let icon_space = if spec.icon.is_some() {
        TITLE_ICON_PX + TITLE_ICON_GAP_PX
    } else {
        0.0
    };
    let max_title =
        (available - metrics::WINDOW_PADDING_PX - close_rect_space - icon_space).max(1.0);
    let galley = ui.painter().layout(
        spec.title.to_owned(),
        title_font(),
        tokens.text(),
        max_title,
    );
    let row_h = metrics::WINDOW_TITLE_BAND_PX.max(galley.size().y + TITLE_PAD_Y_PX);
    let (rect, title_row) =
        ui.allocate_exact_size(egui::vec2(available, row_h), egui::Sense::hover());
    let close_rect = egui::Rect::from_min_size(
        egui::pos2(
            rect.right() - CLOSE_MARGIN_PX - CLOSE_TARGET_PX,
            rect.center().y - CLOSE_TARGET_PX * 0.5,
        ),
        egui::Vec2::splat(CLOSE_TARGET_PX),
    );
    let drag_rect = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(close_rect.left() - CLOSE_TITLE_GAP_PX, rect.max.y),
    );
    if let Some(drag_id) = spec.drag {
        let drag = ui.interact(drag_rect, drag_id, egui::Sense::click_and_drag());
        if let Some(tooltip) = spec.tooltip {
            let _ = drag.on_hover_text(tooltip);
        }
    } else if let Some(tooltip) = spec.tooltip {
        let _ = title_row.on_hover_text(tooltip);
    }
    let close_clicked = close_cross(ui, close_rect, spec.close_label, spec.close_enabled).clicked();
    draw_title_content(ui, rect, &galley, spec.icon, tokens);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, tokens.hairline()),
    );
    close_clicked
}

/// Draw the shared title-bar close cross with its focus ring and accessible name.
pub fn close_cross(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    close_label: &str,
    enabled: bool,
) -> egui::Response {
    let tokens = ThemeTokens::from_ui(ui);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let close = ui.interact(rect, ui.id().with("title-close"), sense);
    let close = close.on_hover_text(close_label);
    let ink = if !enabled {
        tokens.text_muted()
    } else if close.hovered() || close.has_focus() {
        tokens.text()
    } else {
        tokens.text_weak()
    };
    let icon_rect =
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(metrics::WINDOW_ICON_PX));
    paint(ui.painter(), icon_rect, AppIcon::Close, ink);
    paint_focus_ring(
        ui.painter(),
        &close,
        rect,
        metrics::RADIUS_CONTROL_PX,
        tokens.accent(),
    );
    accessibility::button(&close, close_label, enabled, None);
    close
}

fn draw_title_content(
    ui: &egui::Ui,
    rect: egui::Rect,
    galley: &std::sync::Arc<egui::text::Galley>,
    icon: Option<AppIcon>,
    tokens: ThemeTokens,
) {
    let mut left = rect.left() + metrics::WINDOW_PADDING_PX;
    if let Some(icon) = icon {
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(left + TITLE_ICON_PX * 0.5, rect.center().y),
            egui::Vec2::splat(TITLE_ICON_PX),
        );
        paint(ui.painter(), icon_rect, icon, tokens.text());
        left += TITLE_ICON_PX + TITLE_ICON_GAP_PX;
    }
    ui.painter().galley(
        egui::pos2(left, rect.center().y - galley.size().y * 0.5),
        galley.clone(),
        tokens.text(),
    );
}

/// Position the window after the previous frame's title drag, before layout.
fn title_drag_pos(ctx: &egui::Context, area_id: egui::Id) -> Option<egui::Pos2> {
    let drag_id = area_id.with("__title_click");
    let response = ctx.read_response(drag_id)?;
    if !response.dragged() {
        return None;
    }
    let delta = ctx.input(|input| input.pointer.delta());
    if delta == egui::Vec2::ZERO {
        return None;
    }
    let rect = ctx.memory(|memory| memory.area_rect(area_id))?;
    Some(rect.min + delta)
}

/// Apply the shared floating-window body spacing, text sizes and control radii.
pub fn style_window_body(ui: &mut egui::Ui, theme: ThemeTokens) {
    ui.spacing_mut().item_spacing =
        egui::vec2(metrics::WINDOW_ROW_GAP_PX, metrics::WINDOW_ROW_GAP_PX);
    ui.spacing_mut().button_padding = BODY_BUTTON_PADDING;
    ui.spacing_mut().interact_size.y = metrics::WINDOW_CONTROL_HEIGHT_PX;
    ui.spacing_mut().slider_rail_height = metrics::SLIDER_TRACK_PX;
    ui.visuals_mut().override_text_color = Some(theme.text());
    let radius = egui::CornerRadius::same(BODY_CONTROL_RADIUS_PX);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.noninteractive.corner_radius = radius;
    widgets.inactive.corner_radius = radius;
    widgets.hovered.corner_radius = radius;
    widgets.active.corner_radius = radius;
    widgets.open.corner_radius = radius;
    let styles = &mut ui.style_mut().text_styles;
    styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(metrics::WINDOW_TEXT_PX),
    );
    styles.insert(
        egui::TextStyle::Button,
        egui::FontId::proportional(metrics::WINDOW_TEXT_PX),
    );
    styles.insert(
        egui::TextStyle::Small,
        egui::FontId::proportional(metrics::WINDOW_SECONDARY_PX),
    );
    styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::monospace(metrics::WINDOW_SECONDARY_PX),
    );
}

/// Opaque floating window with a shared title bar, drag handle and close cross.
pub struct FloatingWindow<'a> {
    theme: ThemeTokens,
    title: String,
    width: f32,
    id: Option<egui::Id>,
    default_pos: Option<egui::Pos2>,
    current_pos: Option<egui::Pos2>,
    anchor: Option<(egui::Align2, egui::Vec2)>,
    constrain_to: Option<egui::Rect>,
    open: Option<&'a mut bool>,
    close_label: Option<String>,
    close_enabled: bool,
    title_tooltip: Option<String>,
}

impl<'a> FloatingWindow<'a> {
    /// Create a floating window builder with a fixed width.
    pub fn new(theme: ThemeTokens, title: String, width: f32) -> Self {
        Self {
            theme,
            title,
            width,
            id: None,
            default_pos: None,
            current_pos: None,
            anchor: None,
            constrain_to: None,
            open: None,
            close_label: None,
            close_enabled: true,
            title_tooltip: None,
        }
    }

    /// Set a stable window id.
    #[must_use]
    pub fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Bind a close flag to the title close cross.
    #[must_use]
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    /// Set the initial position.
    #[must_use]
    pub fn default_pos(mut self, pos: impl Into<egui::Pos2>) -> Self {
        self.default_pos = Some(pos.into());
        self
    }

    /// Set the current position.
    #[must_use]
    pub fn current_pos(mut self, pos: impl Into<egui::Pos2>) -> Self {
        self.current_pos = Some(pos.into());
        self
    }

    /// Constrain the window to a rectangle.
    #[must_use]
    pub fn constrain_to(mut self, rect: egui::Rect) -> Self {
        self.constrain_to = Some(rect);
        self
    }

    /// Anchor the window to an alignment with an offset.
    #[must_use]
    pub fn anchor(mut self, align: egui::Align2, offset: impl Into<egui::Vec2>) -> Self {
        self.anchor = Some((align, offset.into()));
        self
    }

    /// Windows stay content-sized; this method keeps the egui builder shape.
    #[must_use]
    pub fn resizable(self, _resizable: bool) -> Self {
        self
    }

    /// Windows are never collapsible; this method keeps the egui builder shape.
    #[must_use]
    pub fn collapsible(self, _collapsible: bool) -> Self {
        self
    }

    /// Accessible name and tooltip of the close cross.
    #[must_use]
    pub fn close_label(mut self, label: impl Into<String>) -> Self {
        self.close_label = Some(label.into());
        self
    }

    /// Enable or disable the close cross.
    #[must_use]
    pub fn close_enabled(mut self, enabled: bool) -> Self {
        self.close_enabled = enabled;
        self
    }

    /// Tooltip shown on the title drag row.
    #[must_use]
    pub fn title_tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.title_tooltip = Some(tooltip.into());
        self
    }

    /// Show the window; returns `None` when its close flag is already false.
    pub fn show<R>(
        self,
        ctx: &egui::Context,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<egui::InnerResponse<Option<R>>> {
        let FloatingWindow {
            theme,
            title,
            width,
            id,
            default_pos,
            current_pos,
            anchor,
            constrain_to,
            open,
            close_label,
            close_enabled,
            title_tooltip,
        } = self;
        if open.as_deref().is_some_and(|is_open| !*is_open) {
            return None;
        }
        let area_id = id.unwrap_or_else(|| egui::Id::new(title.clone()));
        let dragged_pos = title_drag_pos(ctx, area_id);
        let margin = metrics::SPACE_M;
        let available = ctx.content_rect();
        let width = width.min((available.width() - margin * 2.0).max(MIN_WINDOW_WIDTH_PX));
        let constrain = constrain_to.unwrap_or_else(|| available.shrink(margin));
        let mut window = egui::Window::new(title.clone())
            .id(area_id)
            .title_bar(false)
            .frame(super::window_frame(theme))
            .auto_sized()
            .default_width(width)
            .min_width(width)
            .max_width(width)
            .resizable(false)
            .collapsible(false)
            .movable(false);
        if let Some(pos) = default_pos {
            window = window.default_pos(pos);
        }
        if let Some(pos) = current_pos {
            window = window.current_pos(pos);
        } else if let Some(pos) = dragged_pos {
            window = window.current_pos(pos);
        }
        window = window.constrain_to(constrain);
        if let Some((align, offset)) = anchor {
            window = window.anchor(align, offset);
        }
        let mut closed = false;
        let label = close_label.unwrap_or_else(|| title.clone());
        let shown = window.show(ctx, |ui| {
            let bar = TitleBar {
                title: &title,
                icon: None,
                close_label: &label,
                close_enabled,
                drag: Some(area_id.with("__title_click")),
                tooltip: title_tooltip.as_deref(),
            };
            if title_bar(ui, bar) {
                closed = true;
            }
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(BODY_MARGIN_PX))
                .show(ui, |ui| {
                    style_window_body(ui, theme);
                    add_contents(ui)
                })
                .inner
        });
        if closed && let Some(open) = open {
            *open = false;
        }
        if let Some(shown) = &shown {
            shown.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Window, true, title.as_str())
            });
        }
        shown
    }
}
