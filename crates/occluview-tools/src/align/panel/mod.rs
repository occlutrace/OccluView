//! The Align Scans window: roles, point pairs, fits, and deviation heatmap.

pub mod brush;

mod map;

pub mod roles;

mod settings;

use eframe::egui;

use crate::align::drag::DragConstraint;
use crate::align::settings::AlignSettings;
use crate::align::tool::AlignTool;
use crate::ui::chip::{CHIP_HEIGHT, CHIP_ROUNDING, ChipState, chip, compact_icon_chip};
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, metrics};

/// Width of the Align panel window in points.
const WINDOW_WIDTH: f32 = 320.0;

/// Height of the fit button in points.
const FIT_BUTTON_HEIGHT: f32 = 34.0;

/// Opacity of the active tab fill.
const TAB_ACTIVE_FILL_OPACITY: f32 = 0.14;

/// Opacity of the hovered tab fill.
const TAB_HOVER_FILL_OPACITY: f32 = 0.07;

/// Opacity of a primary fit button fill.
const PRIMARY_FILL_OPACITY: f32 = 0.14;

/// Opacity of a hovered fit button fill.
const HOVER_FILL_OPACITY: f32 = 0.10;

/// Opacity of the primary fit button border.
const PRIMARY_BORDER_OPACITY: f32 = 0.75;

/// Opacity of the secondary fit button border.
const SECONDARY_BORDER_OPACITY: f32 = 0.35;

/// Animation time for panel state changes, in seconds.
const PANEL_ANIMATION_S: f32 = 0.05;

/// Width of the active tab underline, in points.
const TAB_UNDERLINE_STROKE_PX: f32 = 1.6;

/// Size of the fit button glyph, in points.
const FIT_BUTTON_GLYPH_PX: f32 = 17.0;

/// Left inset of the fit button glyph, in points.
const FIT_BUTTON_GLYPH_LEFT_PX: f32 = 21.0;

/// Gap between the fit button glyph and label, in points.
const FIT_BUTTON_LABEL_GAP_PX: f32 = 9.0;

/// Font size of a primary fit button label, in points.
const FIT_BUTTON_PRIMARY_FONT_PX: f32 = 13.0;

/// Number of manual drag constraint buttons in a row.
const MANUAL_CONSTRAINT_COLUMNS: f32 = 3.0;

/// The tab open in the Align window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignTab {
    /// Fit scans from clicked pairs and inspect the map.
    #[default]
    Automatically,
    /// Drag a scan with constraints and step through history.
    Manually,
}

impl AlignTab {
    fn label_key(self) -> crate::i18n::MessageId {
        match self {
            Self::Automatically => crate::i18n::message_id!("align-tab-auto"),
            Self::Manually => crate::i18n::message_id!("align-tab-manual"),
        }
    }
}

/// What the operator asked for this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignPanelAction {
    /// Run the automatic alignment fit.
    Align,
    /// Search the surface to refine the current placement.
    Refine,
    /// Remove the pending point or last pair.
    Back,
    /// Exchange which scan moves and which stays fixed.
    SwapRoles,
    /// Clear roles, pairs and masks.
    Clear,
    /// Measure deviation at the current placement.
    Measure,
    /// Hide the deviation heatmap.
    HideMap,
    /// Undo the last manual drag step.
    Undo,
    /// Redo the last undone drag step.
    Redo,
    /// Close the session and revert its pose changes.
    Cancel,
    /// Close the session and keep its pose changes.
    Done,
}

/// One frame of window state; the mutable fields carry the operator's edits back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitState {
    /// No authorized fit result exists yet.
    NotReady,
    /// The landed fit is authorized and leaves no doubt.
    Ready,
    /// The landed fit is authorized but leaves doubt.
    Unsure,
}

impl FitState {
    /// Whether a landed fit authorizes the map.
    pub fn ready(self) -> bool {
        !matches!(self, Self::NotReady)
    }
}

/// Worker busy and failure flags for the current frame.
#[derive(Clone, Copy, Debug)]
pub struct WorkerState {
    /// Whether a job is queued or running.
    pub busy: bool,
    /// Whether the worker stopped and cannot take jobs.
    pub worker_failed: bool,
}

impl WorkerState {
    /// Whether the worker can accept new jobs.
    pub fn enabled(self) -> bool {
        !self.busy && !self.worker_failed
    }
}

/// Manual drag history flags.
#[derive(Clone, Copy, Debug)]
pub struct HistoryState {
    /// Whether the session changed any layer pose.
    pub moved: bool,
    /// Whether an earlier drag step can be restored.
    pub can_undo: bool,
    /// Whether an undone drag step can be re-applied.
    pub can_redo: bool,
}

/// Window inputs for one frame; mutable fields carry the operator's edits back.
pub struct AlignPanelView<'a> {
    /// Current point-pair selection.
    pub tool: &'a AlignTool,
    /// Number of layers in the scene, used to place the window.
    pub layer_count: usize,
    /// Alignment settings edited by the panel.
    pub settings: &'a mut AlignSettings,
    /// Drag constraint selected for the manual tab.
    pub constraint: &'a mut DragConstraint,
    /// Whether the exclusion brush is armed; the Manual tab turns it off.
    pub excluding: &'a mut bool,
    /// Set when a tab switch discards a pending point.
    pub drop_pending: &'a mut bool,
    /// Optional status line shown under the controls.
    pub status: Option<&'a str>,
    /// Whether the landed Best fit is authorized and whether it leaves doubt.
    pub fit: FitState,
    /// Display names of the two scans, when both roles are known.
    pub roles: Option<roles::AlignRoles>,
    /// Worker state that gates the controls.
    pub worker: WorkerState,
    /// Manual drag history flags.
    pub history: HistoryState,
    /// Selected tab, updated when the operator switches.
    pub tab: &'a mut AlignTab,
}

/// Show the movable window; returns what the operator asked for.
pub fn show(
    ctx: &egui::Context,
    viewport_rect: egui::Rect,
    scope: egui::Id,
    view: AlignPanelView<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let default_pos = panel_default_pos(viewport_rect, view.layer_count);
    let mut action = None;
    let id = scope.with("occluview_align_window");
    let previous_rect = ctx.memory(|memory| memory.area_rect(id));
    let mut window = theme::window(
        theme::ThemeTokens::from_context(ctx),
        locale.tr(crate::i18n::message_id!("align-panel-title")),
        WINDOW_WIDTH,
    )
    .id(id)
    .default_pos(default_pos)
    .constrain_to(viewport_rect);
    if panel_needs_reanchor(previous_rect, viewport_rect, view.layer_count) {
        window = window.current_pos(default_pos);
    }
    window.show(ctx, |ui| {
        prepare_window_body(ui, WINDOW_WIDTH);
        action = theme::window_contents(ui, viewport_rect.height(), |ui| body(ui, view, locale));
    });
    action
}

fn panel_needs_reanchor(
    previous_rect: Option<egui::Rect>,
    viewport: egui::Rect,
    layer_count: usize,
) -> bool {
    previous_rect.is_some_and(|rect| {
        !viewport.contains_rect(rect)
            || rect.intersects(crate::layers_overlay::layer_overlay_rect(
                viewport,
                layer_count,
            ))
    })
}

fn panel_default_pos(viewport: egui::Rect, layer_count: usize) -> egui::Pos2 {
    let left = (viewport.right() - WINDOW_WIDTH - metrics::SPACE_XL)
        .max(viewport.left() + metrics::SPACE_M);
    let layers = crate::layers_overlay::layer_overlay_rect(viewport, layer_count);
    let top = if left < layers.right() + metrics::SPACE_M {
        layers.bottom() + metrics::SPACE_L
    } else {
        viewport.top() + metrics::SPACE_XL
    };
    egui::pos2(left, top.min(viewport.bottom() - metrics::SPACE_3XL))
}

fn prepare_window_body(ui: &mut egui::Ui, width: f32) {
    ui.set_min_width(width - metrics::SPACE_2XL);
    ui.set_width(width - metrics::SPACE_2XL);
    ui.spacing_mut().item_spacing = egui::vec2(metrics::SPACE_S, metrics::SPACE_XS);
    ui.style_mut().animation_time = PANEL_ANIMATION_S;
}

fn body(
    ui: &mut egui::Ui,
    mut view: AlignPanelView<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let enabled = view.worker.enabled();
    tab_strip(ui, view.tab, locale);
    if *view.tab != AlignTab::Automatically {
        *view.excluding = false;
    }
    *view.drop_pending = *view.tab != AlignTab::Automatically && view.tool.pending().is_some();
    ui.add_space(metrics::SPACE_XS);

    let mut action = match *view.tab {
        AlignTab::Automatically => automatic_tab(ui, &mut view, enabled, locale),
        AlignTab::Manually => manual_tab(ui, view.constraint, view.history, enabled, locale),
    };
    status(ui, view.status);
    // Keep Cancel and Done available while work is in flight.
    action = action.or(commit(ui, view.history.moved, locale));
    action
}

fn tab_strip(ui: &mut egui::Ui, tab: &mut AlignTab, locale: &crate::i18n::LocaleManager) {
    ui.horizontal(|ui| {
        let theme = theme::ThemeTokens::from_ui(ui);
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        for value in [AlignTab::Automatically, AlignTab::Manually] {
            let active = *tab == value;
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT), egui::Sense::click());
            let ink = if active {
                theme.accent()
            } else {
                theme.text_weak()
            };
            let painter = ui.painter();
            if active {
                painter.rect_filled(
                    rect,
                    metrics::RADIUS_CELL_PX,
                    theme.accent().gamma_multiply(TAB_ACTIVE_FILL_OPACITY),
                );
            } else if response.hovered() {
                painter.rect_filled(
                    rect,
                    metrics::RADIUS_CELL_PX,
                    theme.accent().gamma_multiply(TAB_HOVER_FILL_OPACITY),
                );
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect,
                    metrics::RADIUS_CELL_PX,
                    egui::Stroke::new(metrics::FOCUS_STROKE_PX, theme.accent()),
                    egui::StrokeKind::Inside,
                );
            }
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                locale.tr(value.label_key()).as_str(),
                egui::FontId::proportional(metrics::FONT_TOOLBAR_PX),
                ink,
            );
            if active {
                painter.hline(
                    egui::Rangef::new(
                        rect.left() + metrics::SPACE_S,
                        rect.right() - metrics::SPACE_S,
                    ),
                    rect.bottom() - 1.0,
                    egui::Stroke::new(TAB_UNDERLINE_STROKE_PX, theme.accent()),
                );
            }
            if response.clicked() {
                *tab = value;
            }
            crate::ui::accessibility::button(
                &response,
                &locale.tr(value.label_key()),
                true,
                Some(active),
            );
        }
    });
}

fn automatic_tab(
    ui: &mut egui::Ui,
    view: &mut AlignPanelView<'_>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = if roles::show(ui, view.roles.as_ref(), enabled, locale) {
        Some(AlignPanelAction::SwapRoles)
    } else {
        None
    };
    action = action.or(fit_buttons(
        ui,
        view.tool,
        enabled,
        view.worker.busy,
        locale,
    ));
    if view.fit == FitState::Unsure {
        muted_line(ui, &locale.tr(crate::i18n::message_id!("align-fit-unsure")));
    }
    ui.add_space(metrics::SPACE_XS);
    prompt(ui, view.tool, locale);
    action = action.or(back(ui, view.tool, enabled, locale));
    ui.add_space(2.0);
    settings::matching(ui, view.settings, enabled, locale);
    ui.separator();
    settings::exclude(ui, view.excluding, enabled, locale);
    action.or(map::show(
        ui,
        view.settings,
        map::HeatmapGates {
            fit_ready: view.fit.ready(),
            enabled,
            worker_failed: view.worker.worker_failed,
        },
        locale,
    ))
}

fn manual_tab(
    ui: &mut egui::Ui,
    constraint: &mut DragConstraint,
    history: HistoryState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    ui.horizontal(|ui| {
        let width =
            (ui.available_width() - ui.spacing().item_spacing.x * 2.0) / MANUAL_CONSTRAINT_COLUMNS;
        for value in [
            DragConstraint::Free,
            DragConstraint::ZOnly,
            DragConstraint::XyPlane,
        ] {
            if compact_icon_chip(
                ui,
                width,
                value.icon(),
                &locale.tr(value.label_key()),
                ChipState::new(enabled, *constraint == value),
            )
            .on_hover_text(locale.tr(value.hint_key()))
            .clicked()
            {
                *constraint = value;
            }
        }
    });
    muted_line(ui, &locale.tr(constraint.label_key()));
    ui.add_space(2.0);
    muted_line(
        ui,
        &locale.tr(crate::i18n::message_id!("align-manual-drag-hint")),
    );
    ui.add_space(metrics::SPACE_XS);

    let mut action = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if chip(
            ui,
            width,
            Some(AppIcon::Undo),
            &locale.tr(crate::i18n::message_id!("align-undo")),
            ChipState::new(enabled && history.can_undo, false),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-undo-hint")))
        .clicked()
        {
            action = Some(AlignPanelAction::Undo);
        }
        if chip(
            ui,
            width,
            Some(AppIcon::Redo),
            &locale.tr(crate::i18n::message_id!("align-redo")),
            ChipState::new(enabled && history.can_redo, false),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-redo-hint")))
        .clicked()
        {
            action = Some(AlignPanelAction::Redo);
        }
    });
    action
}

fn prompt(ui: &mut egui::Ui, tool: &AlignTool, locale: &crate::i18n::LocaleManager) {
    let placed = tool.pairs().len();
    let text = if tool.moving_layer().is_none() {
        locale.tr(crate::i18n::message_id!("align-prompt-moving"))
    } else if tool.pending().is_some() {
        locale.tr(crate::i18n::message_id!("align-prompt-other"))
    } else if placed == 0 {
        locale.tr(crate::i18n::message_id!("align-prompt-alternate"))
    } else {
        locale.tr_plural(
            crate::i18n::message_id!("align-prompt-placed"),
            &[],
            &[("count", placed)],
        )
    };
    ui.label(
        egui::RichText::new(text)
            .size(metrics::FONT_LABEL_PX)
            .color(theme::ThemeTokens::from_ui(ui).text()),
    );
    ui.add_space(2.0);
}

fn back(
    ui: &mut egui::Ui,
    tool: &AlignTool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let placed = tool.pending().is_some() || !tool.pairs().is_empty();
    let paired = tool.moving_layer().is_some();
    let mut action = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if chip(
            ui,
            width,
            Some(AppIcon::Undo),
            &locale.tr(crate::i18n::message_id!("align-back")),
            ChipState::new(enabled && placed, false),
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-back-hint")))
        .clicked()
        {
            action = Some(AlignPanelAction::Back);
        }
        if chip(
            ui,
            width,
            None,
            &locale.tr(crate::i18n::message_id!("align-clear")),
            ChipState::new(enabled && paired, false),
        )
        .on_hover_text(
            locale
                .tr(crate::i18n::message_id!("align-clear-hint"))
                .as_str(),
        )
        .clicked()
        {
            action = Some(AlignPanelAction::Clear);
        }
    });
    action
}

fn fit_buttons(
    ui: &mut egui::Ui,
    tool: &AlignTool,
    enabled: bool,
    busy: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let refused = if busy {
        Some(locale.tr(crate::i18n::message_id!("align-fit-busy")))
    } else if !enabled {
        Some(locale.tr(crate::i18n::message_id!("align-status-worker-unavailable")))
    } else {
        None
    };
    let mut action = None;
    let width = ui.available_width();
    let align_enabled = tool.can_align() && enabled;
    let mut align = fit_button(
        ui,
        FitButtonSpec {
            width,
            icon: AppIcon::AlignFit,
            label: &format!(
                "1. {}",
                locale.tr(crate::i18n::message_id!("align-fit-perform"))
            ),
            enabled: align_enabled,
            primary: true,
        },
    );
    if align_enabled {
        align = align.on_hover_text(locale.tr(crate::i18n::message_id!("align-fit-perform-hint")));
    } else if let Some(reason) = &refused {
        align = align.on_disabled_hover_text(reason);
    } else {
        align = align
            .on_disabled_hover_text(locale.tr(crate::i18n::message_id!("align-fit-perform-hint")));
    }
    if align.clicked() {
        action = Some(AlignPanelAction::Align);
    }
    let refine_enabled = tool.can_measure() && enabled;
    let mut refine = fit_button(
        ui,
        FitButtonSpec {
            width,
            icon: AppIcon::AlignRefine,
            label: &format!(
                "2. {}",
                locale.tr(crate::i18n::message_id!("align-fit-refine"))
            ),
            enabled: refine_enabled,
            primary: false,
        },
    );
    if refine_enabled {
        refine = refine.on_hover_text(locale.tr(crate::i18n::message_id!("align-fit-refine-hint")));
    } else if let Some(reason) = &refused {
        refine = refine.on_disabled_hover_text(reason);
    } else {
        refine = refine
            .on_disabled_hover_text(locale.tr(crate::i18n::message_id!("align-status-two-scans")));
    }
    if refine.clicked() {
        action = Some(AlignPanelAction::Refine);
    }
    action
}

fn muted_line(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(metrics::FONT_SMALL_PX)
            .color(theme::ThemeTokens::from_ui(ui).text_muted()),
    );
}

fn status(ui: &mut egui::Ui, status: Option<&str>) {
    let Some(status) = status else {
        return;
    };
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(status)
            .size(metrics::FONT_SMALL_PX)
            .color(theme::ThemeTokens::from_ui(ui).text_weak()),
    );
}

fn commit(
    ui: &mut egui::Ui,
    moved: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = None;
    let cancel_hint_moved = locale.tr(crate::i18n::message_id!("align-commit-cancel-hint-moved"));
    let cancel_hint_clean = locale.tr(crate::i18n::message_id!("align-commit-cancel-hint-clean"));
    ui.add_space(metrics::SPACE_S);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if tall_button(
            ui,
            width,
            &locale.tr(crate::i18n::message_id!("align-commit-cancel")),
            false,
        )
        .on_hover_text(if moved {
            cancel_hint_moved.as_str()
        } else {
            cancel_hint_clean.as_str()
        })
        .clicked()
        {
            action = Some(AlignPanelAction::Cancel);
        }
        if tall_button(
            ui,
            width,
            &locale.tr(crate::i18n::message_id!("align-commit-done")),
            true,
        )
        .on_hover_text(
            locale
                .tr(crate::i18n::message_id!("align-commit-done-hint"))
                .as_str(),
        )
        .clicked()
        {
            action = Some(AlignPanelAction::Done);
        }
    });
    action
}

struct FitButtonSpec<'a> {
    width: f32,
    icon: AppIcon,
    label: &'a str,
    enabled: bool,
    primary: bool,
}

fn fit_button(ui: &mut egui::Ui, spec: FitButtonSpec<'_>) -> egui::Response {
    let sense = if spec.enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(spec.enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(spec.width, FIT_BUTTON_HEIGHT), sense)
        })
        .inner;
    let theme = theme::ThemeTokens::from_ui(ui);
    let ink = fit_button_ink(ui, theme, &spec);
    let painter = ui.painter();
    paint_fit_button_surface(ui, rect, &spec, theme, &response);
    paint_fit_button_border(painter, rect, ink, &spec);
    paint_fit_button_content(painter, rect, &spec, ink);
    crate::ui::accessibility::button(&response, spec.label, spec.enabled, None);
    response
}

fn fit_button_ink(
    ui: &egui::Ui,
    theme: theme::ThemeTokens,
    spec: &FitButtonSpec<'_>,
) -> egui::Color32 {
    if !spec.enabled {
        return ui.visuals().weak_text_color();
    }
    if spec.primary {
        theme.accent()
    } else {
        theme.text()
    }
}

fn paint_fit_button_surface(
    ui: &egui::Ui,
    rect: egui::Rect,
    spec: &FitButtonSpec<'_>,
    theme: theme::ThemeTokens,
    response: &egui::Response,
) {
    let painter = ui.painter();
    if spec.enabled && spec.primary {
        painter.rect_filled(
            rect,
            CHIP_ROUNDING,
            theme.accent().gamma_multiply(PRIMARY_FILL_OPACITY),
        );
    }
    if spec.enabled && response.hovered() {
        painter.rect_filled(
            rect,
            CHIP_ROUNDING,
            theme.accent().gamma_multiply(HOVER_FILL_OPACITY),
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CHIP_ROUNDING,
            egui::Stroke::new(metrics::FOCUS_STROKE_PX, theme.accent()),
            egui::StrokeKind::Inside,
        );
    }
}

fn paint_fit_button_border(
    painter: &egui::Painter,
    rect: egui::Rect,
    ink: egui::Color32,
    spec: &FitButtonSpec<'_>,
) {
    let border_opacity = if spec.primary {
        PRIMARY_BORDER_OPACITY
    } else {
        SECONDARY_BORDER_OPACITY
    };
    painter.rect_stroke(
        rect,
        CHIP_ROUNDING,
        egui::Stroke::new(1.0_f32, ink.gamma_multiply(border_opacity)),
        egui::StrokeKind::Middle,
    );
}

fn paint_fit_button_content(
    painter: &egui::Painter,
    rect: egui::Rect,
    spec: &FitButtonSpec<'_>,
    ink: egui::Color32,
) {
    let glyph = egui::Rect::from_center_size(
        egui::pos2(rect.left() + FIT_BUTTON_GLYPH_LEFT_PX, rect.center().y),
        egui::Vec2::splat(FIT_BUTTON_GLYPH_PX),
    );
    crate::ui::icons::paint(painter, glyph, spec.icon, ink);
    painter.text(
        egui::pos2(glyph.right() + FIT_BUTTON_LABEL_GAP_PX, rect.center().y),
        egui::Align2::LEFT_CENTER,
        spec.label,
        egui::FontId::proportional(if spec.primary {
            FIT_BUTTON_PRIMARY_FONT_PX
        } else {
            metrics::FONT_LABEL_PX
        }),
        ink,
    );
}

fn tall_button(ui: &mut egui::Ui, width: f32, label: &str, primary: bool) -> egui::Response {
    if primary {
        let button = egui::Button::new(
            egui::RichText::new(label)
                .size(metrics::FONT_TOOLBAR_PX)
                .strong()
                .color(theme::ThemeTokens::from_ui(ui).on_accent()),
        )
        .fill(theme::ThemeTokens::from_ui(ui).accent())
        .corner_radius(CHIP_ROUNDING);
        ui.add(button.min_size(egui::vec2(width, metrics::ROW_HEIGHT_COMPACT_PX)))
    } else {
        let text = egui::RichText::new(label)
            .size(metrics::FONT_TOOLBAR_PX)
            .color(theme::ThemeTokens::from_ui(ui).text());
        ui.add(egui::Button::new(text).min_size(egui::vec2(width, metrics::ROW_HEIGHT_COMPACT_PX)))
    }
}

#[cfg(test)]
mod tests;
