//! Pane chrome: one header per visible scene and the split divider.

use eframe::egui::{self, Rect, pos2, vec2};

use super::pane_geometry::pane_header_rect;
use super::pointer::VisiblePane;
use crate::app::OccluViewApp;
use crate::app::workspace::commands::WorkspaceCommand;
use crate::app::workspace::input::{GestureKind, PaneTarget};
use crate::app::workspace::layout::{
    DEFAULT_RATIO, EffectiveLayout, MAX_RATIO, MIN_RATIO, WorkspaceLayout,
};
use crate::i18n::message_id;
use crate::ui::accessibility;
use crate::ui::icons::{AppIcon, paint};
use crate::ui::theme::ThemeTokens;

/// Horizontal inset of pane header content in points.
const PANE_HEADER_CONTENT_INSET_X: f32 = 10.0;
/// Width reserved for the pane header action control in points.
const PANE_HEADER_ACTION_WIDTH: f32 = 40.0;
/// Height of the pane header title hit area in points.
const PANE_HEADER_TITLE_HEIGHT: f32 = 26.0;
/// Corner radius of the pane header title hover fill in points.
const PANE_HEADER_TITLE_RADIUS: f32 = 4.0;
/// Left inset of the pane header icon in points.
const PANE_HEADER_ICON_LEFT: f32 = 12.0;
/// Size of the pane header icon in points.
const PANE_HEADER_ICON_SIZE: f32 = 16.0;
/// Font size of the pane header title in points.
const PANE_HEADER_TITLE_FONT_SIZE: f32 = 13.0;
/// Width reserved for the pane header icon and gaps in points.
const PANE_HEADER_TITLE_TEXT_INSET: f32 = 32.0;
/// Left inset of the pane header title text in points.
const PANE_HEADER_TITLE_TEXT_LEFT: f32 = 26.0;
/// Corner radius of the pane header focus ring in points.
const PANE_HEADER_FOCUS_RADIUS: f32 = 3.0;
/// Width of a pane header action control in points.
const PANE_ACTION_WIDTH: f32 = 28.0;
/// Height of a pane header action control in points.
const PANE_ACTION_HEIGHT: f32 = 26.0;
/// Keyboard step for resizing a pane divider.
const PANE_DIVIDER_KEY_STEP: f32 = 0.05;
/// Opacity of the active pane divider highlight.
const PANE_DIVIDER_HIGHLIGHT_OPACITY: f32 = 0.16;
/// Corner radius of a pane header action control in points.
const PANE_ACTION_RADIUS: f32 = 3.0;
/// Inset of the pane header action icon in points.
const PANE_ACTION_ICON_INSET: f32 = 5.0;

struct PaneHeaderView {
    is_active: bool,
    is_split: bool,
    modal_open: bool,
}

impl OccluViewApp {
    /// Draw one pane header and queue its activate, close, and layout commands.
    pub(super) fn show_pane_header(
        &mut self,
        ui: &mut egui::Ui,
        pane: &VisiblePane,
        layout: EffectiveLayout,
        modal_open: bool,
    ) {
        let rect = pane_header_rect(pane.frame);
        let tokens = ThemeTokens::from_ui(ui);
        let view = PaneHeaderView {
            is_active: self.workspace.input.active().scene == pane.key,
            is_split: matches!(layout, EffectiveLayout::SideBySide { .. }),
            modal_open,
        };
        paint_pane_header_chrome(ui, rect, &view, tokens);

        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(("pane-header", pane.pane))
                .max_rect(rect.shrink2(vec2(PANE_HEADER_CONTENT_INSET_X, 2.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    self.show_pane_title(ui, pane, &view, tokens);
                    if view.is_split {
                        self.show_pane_fullscreen_action(ui, pane, &view, tokens);
                    } else if self.workspace.scenes.len() > 1 {
                        self.show_pane_split_action(ui, &view, tokens);
                    }
                });
            },
        );
    }

    fn show_pane_title(
        &mut self,
        ui: &mut egui::Ui,
        pane: &VisiblePane,
        view: &PaneHeaderView,
        tokens: ThemeTokens,
    ) {
        let has_action = view.is_split || self.workspace.scenes.len() > 1;
        let available_title_width = (ui.available_width()
            - if has_action {
                PANE_HEADER_ACTION_WIDTH
            } else {
                0.0
            })
        .max(0.0);
        let (title_rect, title) = ui.allocate_exact_size(
            vec2(available_title_width, PANE_HEADER_TITLE_HEIGHT),
            egui::Sense::click(),
        );
        if !view.modal_open && title.hovered() {
            ui.painter().rect_filled(
                title_rect,
                PANE_HEADER_TITLE_RADIUS,
                tokens.row_hover_fill(),
            );
        }
        let icon_rect = Rect::from_center_size(
            pos2(
                title_rect.left() + PANE_HEADER_ICON_LEFT,
                title_rect.center().y,
            ),
            vec2(PANE_HEADER_ICON_SIZE, PANE_HEADER_ICON_SIZE),
        );
        let ink = if view.is_active {
            tokens.text()
        } else {
            tokens.text_weak()
        };
        paint(ui.painter(), icon_rect, AppIcon::Object, ink);
        let text = egui::RichText::new(&pane.name)
            .strong()
            .size(PANE_HEADER_TITLE_FONT_SIZE)
            .color(ink);
        let galley = egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (available_title_width - PANE_HEADER_TITLE_TEXT_INSET).max(0.0),
            egui::TextStyle::Button,
        );
        ui.painter().with_clip_rect(title_rect).galley(
            pos2(
                title_rect.left() + PANE_HEADER_TITLE_TEXT_LEFT,
                title_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            ink,
        );
        let title_response = title.on_hover_text(format!(
            "{}\n{}",
            pane.name,
            self.ui
                .locale
                .tr(message_id!("workspace-middle-close-hint"))
        ));
        if title_response.has_focus() && !view.modal_open {
            ui.painter().rect_stroke(
                title_response.rect,
                PANE_HEADER_FOCUS_RADIUS,
                egui::Stroke::new(1.0, tokens.accent()),
                egui::StrokeKind::Inside,
            );
        }
        self.apply_pane_title_commands(&title_response, pane, view);
    }

    fn apply_pane_title_commands(
        &mut self,
        title_response: &egui::Response,
        pane: &VisiblePane,
        view: &PaneHeaderView,
    ) {
        accessibility::button(
            title_response,
            &pane.name,
            !view.modal_open,
            Some(view.is_active),
        );
        if title_response.clicked_by(egui::PointerButton::Middle) && !view.modal_open {
            self.workspace
                .commands
                .push_back(WorkspaceCommand::CloseScene { scene: pane.key });
        }
        if title_response.clicked() && !view.modal_open && !view.is_active {
            self.workspace
                .commands
                .push_back(WorkspaceCommand::Activate(PaneTarget {
                    scene: pane.key,
                    pane: pane.pane,
                }));
        }
    }

    fn show_pane_fullscreen_action(
        &mut self,
        ui: &mut egui::Ui,
        pane: &VisiblePane,
        view: &PaneHeaderView,
        tokens: ThemeTokens,
    ) {
        let label = self.ui.locale.tr(message_id!("workspace-fullscreen"));
        let (_, response) = ui.allocate_exact_size(
            vec2(PANE_ACTION_WIDTH, PANE_ACTION_HEIGHT),
            egui::Sense::click(),
        );
        paint_pane_action(
            ui,
            &response,
            AppIcon::FitView,
            if view.is_active {
                tokens.accent()
            } else {
                tokens.text_weak()
            },
            !view.modal_open,
        );
        let response = response.on_hover_text(&label);
        accessibility::button(&response, &label, !view.modal_open, None);
        if response.clicked() && !view.modal_open {
            self.workspace
                .commands
                .push_back(WorkspaceCommand::Activate(PaneTarget {
                    scene: pane.key,
                    pane: pane.pane,
                }));
            self.workspace
                .commands
                .push_back(WorkspaceCommand::SetLayout(WorkspaceLayout::single(
                    pane.pane,
                )));
        }
    }

    fn show_pane_split_action(
        &mut self,
        ui: &mut egui::Ui,
        view: &PaneHeaderView,
        tokens: ThemeTokens,
    ) {
        let label = self.ui.locale.tr(message_id!("workspace-two-views"));
        let (_, response) = ui.allocate_exact_size(
            vec2(PANE_ACTION_WIDTH, PANE_ACTION_HEIGHT),
            egui::Sense::click(),
        );
        paint_pane_action(
            ui,
            &response,
            AppIcon::SplitView,
            tokens.text_weak(),
            !view.modal_open,
        );
        let response = response.on_hover_text(&label);
        accessibility::button(&response, &label, !view.modal_open, None);
        if response.clicked() && !view.modal_open {
            let layout = self
                .workspace
                .saved_split
                .unwrap_or_else(|| self.workspace.default_split());
            self.workspace
                .commands
                .push_back(WorkspaceCommand::SetLayout(layout));
        }
    }

    /// Draw the split divider and queue ratio changes from drag, double-click, and keys.
    /// Drag ratios clamp to the same range as `WorkspaceLayout::with_ratio`.
    pub(super) fn show_divider(
        &mut self,
        ui: &mut egui::Ui,
        layout: EffectiveLayout,
        ctx: &egui::Context,
        modal_open: bool,
    ) {
        let EffectiveLayout::SideBySide {
            left,
            right,
            divider,
        } = layout
        else {
            return;
        };
        let tokens = ThemeTokens::from_ui(ui);
        let id = egui::Id::new("workspace-scene-divider");
        let response = ui
            .interact(divider, id, egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let label = self.ui.locale.tr(message_id!("workspace-divider"));
        let current_ratio = match self.workspace.layout {
            WorkspaceLayout::SideBySide { ratio, .. } => ratio,
            WorkspaceLayout::Single { .. } => return,
        };
        if modal_open {
            accessibility::slider(&response, &label, false, f64::from(current_ratio));
            return;
        }

        let mut ratio = current_ratio;
        accessibility::slider(&response, &label, true, f64::from(ratio));
        if response.double_clicked() {
            ratio = DEFAULT_RATIO;
        } else if response.dragged_by(egui::PointerButton::Primary)
            && self
                .workspace
                .input
                .capture()
                .is_some_and(|owner| owner.kind == GestureKind::DividerResize)
        {
            if let Some(pointer) = ctx.input(|input| input.pointer.interact_pos()) {
                let content_width = (left.rect.width() + right.rect.width()).max(1.0);
                ratio = ((pointer.x - left.rect.left() - divider.width() * 0.5) / content_width)
                    .clamp(MIN_RATIO, MAX_RATIO);
            }
        } else if response.has_focus() {
            let step = PANE_DIVIDER_KEY_STEP;
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft))
            {
                ratio -= step;
            }
            if ctx
                .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight))
            {
                ratio += step;
            }
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Home)) {
                ratio = DEFAULT_RATIO;
            }
        }
        let next_layout = self.workspace.layout.with_ratio(ratio);
        if next_layout != self.workspace.layout {
            self.workspace
                .commands
                .push_back(WorkspaceCommand::SetLayout(next_layout));
        }
        if response.has_focus() {
            ui.painter().rect_filled(
                divider.shrink(2.0),
                2.0,
                tokens
                    .accent()
                    .gamma_multiply(PANE_DIVIDER_HIGHLIGHT_OPACITY),
            );
            ui.painter().rect_stroke(
                divider.shrink(1.0),
                2.0,
                egui::Stroke::new(1.0, tokens.accent()),
                egui::StrokeKind::Inside,
            );
        }
    }
}

fn paint_pane_header_chrome(ui: &egui::Ui, rect: Rect, view: &PaneHeaderView, tokens: ThemeTokens) {
    ui.painter().rect_filled(rect, 0.0, tokens.toolbar_fill());
    let separator_y = rect.bottom()
        - if view.is_active && view.is_split {
            1.0
        } else {
            0.5
        };
    ui.painter().line_segment(
        [
            pos2(rect.left(), separator_y),
            pos2(rect.right(), separator_y),
        ],
        if view.is_active && view.is_split {
            egui::Stroke::new(2.0, tokens.accent())
        } else {
            egui::Stroke::new(1.0, tokens.hairline())
        },
    );
}

fn paint_pane_action(
    ui: &egui::Ui,
    response: &egui::Response,
    icon: AppIcon,
    ink: egui::Color32,
    enabled: bool,
) {
    let rect = response.rect;
    let tokens = ThemeTokens::from_ui(ui);
    if enabled && (response.hovered() || response.has_focus()) {
        ui.painter()
            .rect_filled(rect, PANE_ACTION_RADIUS, tokens.row_hover_fill());
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                PANE_ACTION_RADIUS,
                egui::Stroke::new(1.0, tokens.accent()),
                egui::StrokeKind::Inside,
            );
        }
    }
    paint(ui.painter(), rect.shrink(PANE_ACTION_ICON_INSET), icon, ink);
}
