//! The Align Scans window: roles, point pairs, fits, and deviation heatmap.

pub mod brush;

mod map;

pub mod roles;

mod settings;

use eframe::egui;

use crate::align::drag::DragConstraint;
use crate::align::settings::AlignSettings;
use crate::align::tool::AlignTool;
use crate::ui::icons::AppIcon;
use crate::ui::theme::{self, ButtonKind, Segment, metrics};

/// Width of the Align panel window in points.
const WINDOW_WIDTH: f32 = 288.0;

/// Animation time for panel state changes, in seconds.
const PANEL_ANIMATION_S: f32 = 0.05;

/// Diameter of one pair marker in the progress row, in points.
const PAIR_DOT_PX: f32 = 16.0;

/// Pair markers shown before the row collapses to a count.
const PAIR_DOTS_MAX: usize = 6;

/// Pairs a point fit needs; fewer are drawn as empty markers.
const PAIR_DOTS_MIN: usize = 2;

/// The one action the window draws filled: what the operator does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NextStep {
    /// Keep clicking points; no button is filled.
    Points,
    /// Run the point fit.
    Align,
    /// Run Best fit.
    Refine,
    /// Keep the result.
    Done,
}

impl NextStep {
    fn automatic(fit: FitState, tool: &AlignTool) -> Self {
        match fit {
            FitState::Ready | FitState::Unsure => Self::Done,
            FitState::Seated => Self::Refine,
            FitState::NotReady if tool.can_align() => Self::Align,
            FitState::NotReady => Self::Points,
        }
    }
}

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
    /// The scans sit on the clicked points; Best fit has not run.
    Seated,
    /// The landed fit is authorized and leaves no doubt.
    Ready,
    /// The landed fit is authorized but leaves doubt.
    Unsure,
}

impl FitState {
    /// Whether a landed fit authorizes the map.
    pub fn ready(self) -> bool {
        matches!(self, Self::Ready | Self::Unsure)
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
    let title_tooltip = (*view.tab == AlignTab::Manually)
        .then(|| locale.tr(crate::i18n::message_id!("align-manual-drag-hint")));
    let mut open = true;
    let mut window = theme::window(
        theme::ThemeTokens::from_context(ctx),
        locale.tr(crate::i18n::message_id!("align-panel-title")),
        WINDOW_WIDTH,
    )
    .id(id)
    .default_pos(default_pos)
    .constrain_to(viewport_rect)
    .open(&mut open)
    .close_label(locale.tr(crate::i18n::message_id!("align-commit-cancel")));
    if let Some(tooltip) = title_tooltip {
        window = window.title_tooltip(tooltip);
    }
    if panel_needs_reanchor(previous_rect, viewport_rect, view.layer_count) {
        window = window.current_pos(default_pos);
    }
    let shown = window.show(ctx, |ui| {
        action = theme::window_contents(ui, viewport_rect.height(), |ui| body(ui, view, locale));
    });
    if let Some(shown) = shown {
        theme::ring_window_title(ctx, &shown.response);
    }
    if open {
        action
    } else {
        action.or(Some(AlignPanelAction::Cancel))
    }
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

fn body(
    ui: &mut egui::Ui,
    mut view: AlignPanelView<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    ui.style_mut().animation_time = PANEL_ANIMATION_S;
    let enabled = view.worker.enabled();
    tab_strip(ui, view.tab, locale);
    if *view.tab != AlignTab::Automatically {
        *view.excluding = false;
    }
    *view.drop_pending = *view.tab != AlignTab::Automatically && view.tool.pending().is_some();

    let next = match *view.tab {
        AlignTab::Automatically => NextStep::automatic(view.fit, view.tool),
        AlignTab::Manually if view.history.moved => NextStep::Done,
        AlignTab::Manually => NextStep::Points,
    };
    let mut action = match *view.tab {
        AlignTab::Automatically => automatic_tab(ui, &mut view, next, enabled, locale),
        AlignTab::Manually => manual_tab(ui, view.constraint, view.history, enabled, locale),
    };
    status(ui, view.status);
    // Keep Cancel and Done available while work is in flight.
    action = action.or(commit(
        ui,
        view.history.moved,
        next == NextStep::Done,
        locale,
    ));
    action
}

fn tab_strip(ui: &mut egui::Ui, tab: &mut AlignTab, locale: &crate::i18n::LocaleManager) {
    let auto = locale.tr(AlignTab::Automatically.label_key());
    let manual = locale.tr(AlignTab::Manually.label_key());
    let segments = [
        Segment::new(&auto, *tab == AlignTab::Automatically).with_icon(AppIcon::AlignFit),
        Segment::new(&manual, *tab == AlignTab::Manually).with_icon(AppIcon::MovePlane),
    ];
    if let Some(index) = theme::segmented(ui, &segments) {
        *tab = if index == 0 {
            AlignTab::Automatically
        } else {
            AlignTab::Manually
        };
    }
}

fn automatic_tab(
    ui: &mut egui::Ui,
    view: &mut AlignPanelView<'_>,
    next: NextStep,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = if roles::show(ui, view.roles.as_ref(), enabled, locale) {
        Some(AlignPanelAction::SwapRoles)
    } else {
        None
    };
    prompt(ui, view.tool, locale);
    action = action.or(points_row(ui, view.tool, enabled, locale));
    action = action.or(fit_buttons(
        ui,
        view.tool,
        next,
        enabled,
        view.worker.busy,
        locale,
    ));
    if view.fit == FitState::Unsure {
        unsure(ui, locale);
    }
    ui.add_space(metrics::SPACE_2XS);
    settings::orientation(ui, view.settings, enabled, locale);
    let gates = map::HeatmapGates {
        fit_ready: view.fit.ready(),
        enabled,
        worker_failed: view.worker.worker_failed,
    };
    let half = half_width(ui);
    ui.horizontal(|ui| {
        settings::exclude(ui, half, view.excluding, enabled, locale);
        action = action.or(map::toggle(ui, half, view.settings, gates, locale));
    });
    action = action.or(map::range(ui, view.settings, gates, locale));
    settings::influence(ui, view.settings, enabled, locale);
    action
}

fn manual_tab(
    ui: &mut egui::Ui,
    constraint: &mut DragConstraint,
    history: HistoryState,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    instruction(
        ui,
        crate::i18n::message_id!("align-prompt-drag"),
        crate::i18n::message_id!("align-manual-drag-hint"),
        locale,
    );
    let values = [
        DragConstraint::Free,
        DragConstraint::ZOnly,
        DragConstraint::XyPlane,
    ];
    let labels: Vec<String> = values
        .iter()
        .map(|value| locale.tr(value.label_key()))
        .collect();
    let hints: Vec<String> = values
        .iter()
        .map(|value| locale.tr(value.hint_key()))
        .collect();
    let segments: Vec<Segment<'_>> = values
        .iter()
        .enumerate()
        .map(|(index, value)| Segment {
            icon: Some(value.icon()),
            label: &labels[index],
            tooltip: Some(&hints[index]),
            enabled,
            active: *constraint == *value,
        })
        .collect();
    if let Some(index) = theme::picture_choice(ui, &segments)
        && let Some(value) = values.get(index)
    {
        *constraint = *value;
    }

    let mut action = None;
    let half = half_width(ui);
    ui.horizontal(|ui| {
        let undo = locale.tr(crate::i18n::message_id!("align-undo"));
        if theme::window_button_sized(
            ui,
            half,
            Some(AppIcon::Undo),
            &undo,
            ButtonKind::Quiet,
            enabled && history.can_undo,
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-undo-hint")))
        .clicked()
        {
            action = Some(AlignPanelAction::Undo);
        }
        let redo = locale.tr(crate::i18n::message_id!("align-redo"));
        if theme::window_button_sized(
            ui,
            half,
            Some(AppIcon::Redo),
            &redo,
            ButtonKind::Quiet,
            enabled && history.can_redo,
        )
        .on_hover_text(locale.tr(crate::i18n::message_id!("align-redo-hint")))
        .clicked()
        {
            action = Some(AlignPanelAction::Redo);
        }
    });
    action
}

/// Width of one of two equal cells on a row.
fn half_width(ui: &egui::Ui) -> f32 {
    ((ui.available_width() - metrics::WINDOW_ROW_GAP_PX) * 0.5).max(1.0)
}

/// What to click now, while the point fit still lacks points. The pair markers
/// and the filled button take over once it has them.
fn prompt(ui: &mut egui::Ui, tool: &AlignTool, locale: &crate::i18n::LocaleManager) {
    let pending = tool.pending().is_some();
    let key = if tool.moving_layer().is_none() {
        crate::i18n::message_id!("align-prompt-moving")
    } else if pending {
        crate::i18n::message_id!("align-prompt-other")
    } else {
        match tool.pairs().len() {
            0 => crate::i18n::message_id!("align-prompt-alternate"),
            1 => crate::i18n::message_id!("align-prompt-more"),
            _ => return,
        }
    };
    instruction(
        ui,
        key,
        crate::i18n::message_id!("align-prompt-hint"),
        locale,
    );
}

/// One short instruction line with the whole explanation on hover.
fn instruction(
    ui: &mut egui::Ui,
    line: crate::i18n::MessageId,
    hint: crate::i18n::MessageId,
    locale: &crate::i18n::LocaleManager,
) {
    ui.label(
        egui::RichText::new(locale.tr(line))
            .size(metrics::WINDOW_TEXT_PX)
            .strong()
            .color(theme::ThemeTokens::from_ui(ui).text()),
    )
    .on_hover_text(locale.tr(hint));
}

/// Back and Clear, with one numbered marker per pair at the right.
fn points_row(
    ui: &mut egui::Ui,
    tool: &AlignTool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let placed = tool.pending().is_some() || !tool.pairs().is_empty();
    let chosen = tool.moving_layer().is_some();
    let mut action = None;
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let back = locale.tr(crate::i18n::message_id!("align-back"));
            if theme::quiet_icon_button(ui, AppIcon::Undo, &back, enabled && placed)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-back-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Back);
            }
            let clear = locale.tr(crate::i18n::message_id!("align-clear"));
            if theme::quiet_icon_button(ui, AppIcon::Close, &clear, enabled && chosen)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-clear-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Clear);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                pair_dots(ui, tool, locale);
            });
        },
    );
    action
}

/// Draw the pair markers right to left: filled for a pair, outlined in the
/// accent for a half-placed one, faint for one the point fit still needs.
fn pair_dots(ui: &mut egui::Ui, tool: &AlignTool, locale: &crate::i18n::LocaleManager) {
    let tokens = theme::ThemeTokens::from_ui(ui);
    let pairs = tool.pairs().len();
    let started = pairs + usize::from(tool.pending().is_some());
    let total = started.max(PAIR_DOTS_MIN);
    let hint = locale.tr_plural(
        crate::i18n::message_id!("align-prompt-placed"),
        &[],
        &[("count", pairs)],
    );
    ui.spacing_mut().item_spacing.x = metrics::SPACE_XS;
    let shown = if total > PAIR_DOTS_MAX { 1 } else { total };
    for slot in (0..shown).rev() {
        let number = if total > PAIR_DOTS_MAX {
            started
        } else {
            slot + 1
        };
        let (rect, response) =
            ui.allocate_exact_size(egui::Vec2::splat(PAIR_DOT_PX), egui::Sense::hover());
        let filled = number <= pairs;
        let pending = !filled && number <= started;
        let painter = ui.painter();
        let radius = PAIR_DOT_PX * 0.5 - 0.5;
        if filled {
            painter.circle_filled(rect.center(), radius, tokens.accent());
        } else {
            let ring = if pending {
                egui::Stroke::new(metrics::FOCUS_STROKE_PX, tokens.accent())
            } else {
                egui::Stroke::new(1.0_f32, tokens.panel_stroke())
            };
            painter.circle_stroke(rect.center(), radius, ring);
        }
        let ink = if filled {
            tokens.on_accent()
        } else if pending {
            tokens.text()
        } else {
            tokens.text_muted()
        };
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            egui::FontId::proportional(metrics::FONT_CAPTION_PX),
            ink,
        );
        response.on_hover_text(hint.as_str());
    }
}

fn fit_buttons(
    ui: &mut egui::Ui,
    tool: &AlignTool,
    next: NextStep,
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
    let width = half_width(ui);
    let align_enabled = tool.can_align() && enabled;
    let refine_enabled = tool.can_measure() && enabled;
    ui.horizontal(|ui| {
        let mut align = fit_button(
            ui,
            FitButtonSpec {
                width,
                icon: AppIcon::AlignFit,
                label: &locale.tr(crate::i18n::message_id!("align-fit-perform")),
                enabled: align_enabled,
                primary: next == NextStep::Align,
            },
        );
        if align_enabled {
            align =
                align.on_hover_text(locale.tr(crate::i18n::message_id!("align-fit-perform-hint")));
        } else if let Some(reason) = &refused {
            align = align.on_disabled_hover_text(reason);
        } else {
            align = align.on_disabled_hover_text(
                locale.tr(crate::i18n::message_id!("align-fit-perform-hint")),
            );
        }
        if align.clicked() {
            action = Some(AlignPanelAction::Align);
        }
        let mut refine = fit_button(
            ui,
            FitButtonSpec {
                width,
                icon: AppIcon::AlignRefine,
                label: &locale.tr(crate::i18n::message_id!("align-fit-refine")),
                enabled: refine_enabled,
                primary: next == NextStep::Refine,
            },
        );
        if refine_enabled {
            refine =
                refine.on_hover_text(locale.tr(crate::i18n::message_id!("align-fit-refine-hint")));
        } else if let Some(reason) = &refused {
            refine = refine.on_disabled_hover_text(reason);
        } else {
            refine = refine.on_disabled_hover_text(
                locale.tr(crate::i18n::message_id!("align-status-two-scans")),
            );
        }
        if refine.clicked() {
            action = Some(AlignPanelAction::Refine);
        }
    });
    action
}

/// The landed fit leaves doubt: say where to look.
fn unsure(ui: &mut egui::Ui, locale: &crate::i18n::LocaleManager) {
    let warning = theme::ThemeTokens::from_ui(ui).warning();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            egui::Vec2::splat(metrics::WINDOW_ICON_PX),
            egui::Sense::hover(),
        );
        crate::ui::icons::paint(ui.painter(), rect, AppIcon::Warn, warning);
        let unsure = locale.tr(crate::i18n::message_id!("align-fit-unsure"));
        theme::short_label(ui, &unsure, |text| {
            text.size(metrics::WINDOW_SECONDARY_PX).color(warning)
        });
    });
}

fn status(ui: &mut egui::Ui, status: Option<&str>) {
    if let Some(status) = status {
        let ink = theme::ThemeTokens::from_ui(ui).text_weak();
        theme::short_label(ui, status, |text| {
            text.size(metrics::WINDOW_SECONDARY_PX).color(ink)
        });
    }
}

fn commit(
    ui: &mut egui::Ui,
    moved: bool,
    done_is_next: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action = None;
    let cancel_hint_moved = locale.tr(crate::i18n::message_id!("align-commit-cancel-hint-moved"));
    let cancel_hint_clean = locale.tr(crate::i18n::message_id!("align-commit-cancel-hint-clean"));
    ui.add_space(metrics::SPACE_2XS);
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let done = locale.tr(crate::i18n::message_id!("align-commit-done"));
            let kind = if done_is_next {
                ButtonKind::Primary
            } else {
                ButtonKind::Quiet
            };
            if theme::window_button(ui, Some(AppIcon::Check), &done, kind, true)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-commit-done-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Done);
            }
            let cancel = locale.tr(crate::i18n::message_id!("align-commit-cancel"));
            if theme::quiet_icon_button(ui, AppIcon::Close, &cancel, true)
                .on_hover_text(if moved {
                    cancel_hint_moved.as_str()
                } else {
                    cancel_hint_clean.as_str()
                })
                .clicked()
            {
                action = Some(AlignPanelAction::Cancel);
            }
        },
    );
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
    let FitButtonSpec {
        width,
        icon,
        label,
        enabled,
        primary,
    } = spec;
    let kind = if primary && enabled {
        ButtonKind::Primary
    } else {
        ButtonKind::Quiet
    };
    theme::window_button_sized(ui, width, Some(icon), label, kind, enabled)
}

#[cfg(test)]
mod tests;
