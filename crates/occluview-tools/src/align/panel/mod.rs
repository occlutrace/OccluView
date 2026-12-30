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
const WINDOW_WIDTH: f32 = 320.0;

/// Animation time for panel state changes, in seconds.
const PANEL_ANIMATION_S: f32 = 0.05;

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
        ui.label(
            egui::RichText::new(locale.tr(crate::i18n::message_id!("align-fit-unsure")))
                .size(metrics::WINDOW_SECONDARY_PX)
                .color(theme::ThemeTokens::from_ui(ui).warning()),
        );
    }
    prompt(ui, view.tool, locale);
    action = action.or(back(ui, view.tool, enabled, locale));
    settings::matching(ui, view.settings, enabled, locale);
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
    if let Some(index) = theme::segmented(ui, &segments)
        && let Some(value) = values.get(index)
    {
        *constraint = *value;
    }

    let mut action = None;
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let undo = locale.tr(crate::i18n::message_id!("align-undo"));
            if theme::quiet_icon_button(ui, AppIcon::Undo, &undo, enabled && history.can_undo)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-undo-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Undo);
            }
            let redo = locale.tr(crate::i18n::message_id!("align-redo"));
            if theme::quiet_icon_button(ui, AppIcon::Redo, &redo, enabled && history.can_redo)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-redo-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Redo);
            }
        },
    );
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
            .size(metrics::WINDOW_TEXT_PX)
            .color(theme::ThemeTokens::from_ui(ui).text()),
    );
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
            if theme::quiet_button(ui, &clear, enabled && paired)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-clear-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Clear);
            }
        },
    );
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

fn status(ui: &mut egui::Ui, status: Option<&str>) {
    let Some(status) = status else {
        return;
    };
    ui.label(
        egui::RichText::new(status)
            .size(metrics::WINDOW_SECONDARY_PX)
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
    let available = ui.available_width().max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(available, metrics::WINDOW_CONTROL_HEIGHT_PX),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let done = locale.tr(crate::i18n::message_id!("align-commit-done"));
            let done_width = theme::button_width(ui, None, &done);
            if tall_button(ui, done_width, &done, true)
                .on_hover_text(locale.tr(crate::i18n::message_id!("align-commit-done-hint")))
                .clicked()
            {
                action = Some(AlignPanelAction::Done);
            }
            let cancel = locale.tr(crate::i18n::message_id!("align-commit-cancel"));
            let cancel_width = theme::button_width(ui, None, &cancel);
            if tall_button(ui, cancel_width, &cancel, false)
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
}

fn fit_button(ui: &mut egui::Ui, spec: FitButtonSpec<'_>) -> egui::Response {
    let FitButtonSpec {
        width,
        icon,
        label,
        enabled,
    } = spec;
    theme::window_button_sized(ui, width, Some(icon), label, ButtonKind::Quiet, enabled)
}

fn tall_button(ui: &mut egui::Ui, width: f32, label: &str, primary: bool) -> egui::Response {
    theme::window_button_sized(
        ui,
        width,
        None,
        label,
        if primary {
            ButtonKind::Primary
        } else {
            ButtonKind::Quiet
        },
        true,
    )
}

#[cfg(test)]
mod tests;
