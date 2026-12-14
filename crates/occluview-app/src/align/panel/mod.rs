//! The Align Scans window: role row, point pairs, best fit, refinement, and the
//! deviation heatmap. Its Manual tab sets the drag constraint and history steps;
//! the drag itself runs in the viewport. It shares the mesh-editor window chrome,
//! and scan roles follow the click order or a guess from scene order.

pub(crate) mod brush;
pub(crate) mod map;
pub(crate) mod roles;
pub(crate) mod settings;

use eframe::egui;

use crate::align::drag::DragConstraint;
use crate::align::tool::AlignTool;
use crate::align::settings::AlignSettings;
use crate::ui::icons::AppIcon;
use crate::ui::ui_theme;

/// Fixed window width, at the mesh editor's maximum.
const WINDOW_WIDTH: f32 = 320.0;
const FIT_BUTTON_HEIGHT: f32 = 34.0;
pub(crate) const CHIP_HEIGHT: f32 = 26.0;
/// Corner radius shared by every window control.
pub(crate) const CHIP_ROUNDING: f32 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AlignTab {
    #[default]
    Automatically,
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
pub(crate) enum AlignPanelAction {
    Align,
    Refine,
    /// Undo the last click: the pending point first, then the pair.
    Back,
    SwapRoles,
    Clear,
    Measure,
    HideMap,
    Undo,
    Redo,
    Cancel,
    Done,
}

/// Everything the window needs to draw itself.
// These flags represent independent session facts.
#[expect(clippy::struct_excessive_bools)]
pub(crate) struct AlignPanelView<'a> {
    pub(crate) tool: &'a AlignTool,
    pub(crate) layer_count: usize,
    pub(crate) settings: &'a mut AlignSettings,
    pub(crate) constraint: &'a mut DragConstraint,
    pub(crate) excluding: &'a mut bool,
    pub(crate) drop_pending: &'a mut bool,
    /// The last thing that happened, in a sentence.
    pub(crate) status: Option<&'a str>,
    /// Whether the geometry leaves the landed Best fit in doubt.
    pub(crate) fit_unsure: bool,
    /// Whether a landed fit authorizes a heatmap.
    pub(crate) fit_ready: bool,
    pub(crate) roles: Option<crate::align::panel::roles::AlignRoles>,
    pub(crate) busy: bool,
    /// Whether the worker stopped and cannot accept another job.
    pub(crate) worker_failed: bool,
    /// Whether anything has actually moved this session.
    pub(crate) moved: bool,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) tab: &'a mut AlignTab,
}

/// Show the movable window; returns what the operator asked for.
pub(crate) fn show(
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
    let mut window = ui_theme::window(
        ui_theme::ThemeTokens::from_context(ctx),
        locale.text(crate::i18n::message_id!("align-panel-title")),
        WINDOW_WIDTH,
    )
    .id(id)
    .default_pos(default_pos)
    .constrain_to(viewport_rect)
    .resizable(false)
    .collapsible(false);
    if panel_needs_reanchor(previous_rect, viewport_rect, view.layer_count) {
        window = window.current_pos(default_pos);
    }
    window.show(ctx, |ui| {
        ui.set_min_width(WINDOW_WIDTH - 24.0);
        ui.set_width(WINDOW_WIDTH - 24.0);
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        ui.style_mut().animation_time = 0.05;
        action = ui_theme::window_contents(ui, viewport_rect.height(), |ui| body(ui, view, locale));
    });
    action
}

/// Whether a saved panel position would cover Layers or leave the viewport.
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

/// Top right when there is room, else below Layers.
fn panel_default_pos(viewport: egui::Rect, layer_count: usize) -> egui::Pos2 {
    let left = (viewport.right() - WINDOW_WIDTH - 16.0).max(viewport.left() + 8.0);
    let layers = crate::layers_overlay::layer_overlay_rect(viewport, layer_count);
    let top = if left < layers.right() + 8.0 {
        layers.bottom() + 12.0
    } else {
        viewport.top() + 16.0
    };
    egui::pos2(left, top.min(viewport.bottom() - 40.0))
}

/// The window body: the open tab, then the commit row both tabs share.
fn body(
    ui: &mut egui::Ui,
    mut view: AlignPanelView<'_>,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let enabled = !view.busy && !view.worker_failed;
    tab_strip(ui, view.tab, locale);
    if *view.tab != AlignTab::Automatically {
        *view.excluding = false;
    }
    // The Manually tab draws no arrows, so a pending point cannot be completed there.
    *view.drop_pending = *view.tab != AlignTab::Automatically && view.tool.pending().is_some();
    ui.add_space(4.0);

    let mut action = match *view.tab {
        AlignTab::Automatically => automatically(ui, &mut view, enabled, locale),
        AlignTab::Manually => manually(
            ui,
            view.constraint,
            view.can_undo,
            view.can_redo,
            enabled,
            locale,
        ),
    };
    status(ui, view.status);
    // Keep Cancel and Done available while work is in flight.
    action = action.or(commit(ui, view.moved, locale));
    action
}

fn tab_strip(ui: &mut egui::Ui, tab: &mut AlignTab, locale: &crate::i18n::LocaleManager) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        for value in [AlignTab::Automatically, AlignTab::Manually] {
            let active = *tab == value;
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT), egui::Sense::click());
            let ink = if active {
                ui_theme::ThemeTokens::from_ui(ui).accent()
            } else {
                ui_theme::ThemeTokens::from_ui(ui).text_weak()
            };
            let painter = ui.painter();
            if active {
                painter.rect_filled(rect, 4.0, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.14));
            } else if response.hovered() {
                painter.rect_filled(rect, 4.0, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.07));
            }
            if response.has_focus() {
                painter.rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.2_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
                    egui::StrokeKind::Inside,
                );
            }
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                locale.tr(value.label_key()).as_str(),
                egui::FontId::proportional(12.5),
                ink,
            );
            if active {
                painter.hline(
                    egui::Rangef::new(rect.left() + 6.0, rect.right() - 6.0),
                    rect.bottom() - 1.0,
                    egui::Stroke::new(1.6_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
                );
            }
            if response.clicked() {
                *tab = value;
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    active,
                    locale.tr(value.label_key()),
                )
            });
        }
    });
}

/// The Automatically tab: arrows, the two fits, and what feeds them.
fn automatically(
    ui: &mut egui::Ui,
    view: &mut AlignPanelView<'_>,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    let mut action =
        if crate::align::panel::roles::show(ui, view.roles.as_ref(), enabled, locale) {
            Some(AlignPanelAction::SwapRoles)
        } else {
            None
        };
    action = action.or(fits(ui, view.tool, enabled, view.busy, locale));
    if view.fit_ready && view.fit_unsure {
        muted_line(ui, &locale.tr(crate::i18n::message_id!("align-fit-unsure")));
    }
    ui.add_space(4.0);
    prompt(ui, view.tool, locale);
    action = action.or(back(ui, view.tool, enabled, locale));
    ui.add_space(2.0);
    crate::align::panel::settings::matching(ui, view.settings, enabled, locale);
    ui.separator();
    crate::align::panel::settings::exclude(ui, view.excluding, enabled, locale);
    action.or(map::show(
        ui,
        view.settings,
        view.fit_ready,
        enabled,
        locale,
    ))
}

/// The Manually tab: the three drag constraints and the history buttons.
// The window inputs have no shared owner.
#[expect(clippy::too_many_arguments)]
fn manually(
    ui: &mut egui::Ui,
    constraint: &mut DragConstraint,
    can_undo: bool,
    can_redo: bool,
    enabled: bool,
    locale: &crate::i18n::LocaleManager,
) -> Option<AlignPanelAction> {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0;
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
                true,
                *constraint == value,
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
    // The drag hint states that any scan under the cursor moves, the fixed one included.
    muted_line(
        ui,
        &locale.tr(crate::i18n::message_id!("align-manual-drag-hint")),
    );
    ui.add_space(4.0);

    let mut action = None;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if chip(
            ui,
            width,
            Some(AppIcon::Undo),
            &locale.tr(crate::i18n::message_id!("align-undo")),
            enabled && can_undo,
            false,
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
            enabled && can_redo,
            false,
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
    ui.label(egui::RichText::new(text).size(12.0).color(ui_theme::ThemeTokens::from_ui(ui).text()));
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
            enabled && placed,
            false,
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
            enabled && paired,
            false,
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

/// The two fit buttons: rough point fit, then local surface refinement.
fn fits(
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
        width,
        AppIcon::AlignFit,
        &format!(
            "1. {}",
            locale.tr(crate::i18n::message_id!("align-fit-perform"))
        ),
        align_enabled,
        true,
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
        width,
        AppIcon::AlignRefine,
        &format!(
            "2. {}",
            locale.tr(crate::i18n::message_id!("align-fit-refine"))
        ),
        refine_enabled,
        false,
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
            .size(11.0)
            .color(ui_theme::ThemeTokens::from_ui(ui).text_muted()),
    );
}

fn status(ui: &mut egui::Ui, status: Option<&str>) {
    let Some(status) = status else {
        return;
    };
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(status)
            .size(11.0)
            .color(ui_theme::ThemeTokens::from_ui(ui).text_weak()),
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
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if tall_button(ui, width, &locale.tr(crate::i18n::message_id!("align-commit-cancel")), false)
            .on_hover_text(if moved {
                cancel_hint_moved.as_str()
            } else {
                cancel_hint_clean.as_str()
            })
            .clicked()
        {
            action = Some(AlignPanelAction::Cancel);
        }
        if tall_button(ui, width, &locale.tr(crate::i18n::message_id!("align-commit-done")), true)
            .on_hover_text(locale.tr(crate::i18n::message_id!("align-commit-done-hint")).as_str())
            .clicked()
        {
            action = Some(AlignPanelAction::Done);
        }
    });
    action
}

/// A compact control: optional glyph, then a label, on a rounded plate.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    chip_with_accessibility(ui, width, icon, label, label, enabled, active)
}

/// An icon-only chip with a separate label for AccessKit.
#[allow(clippy::too_many_arguments)]
fn compact_icon_chip(
    ui: &mut egui::Ui,
    width: f32,
    icon: AppIcon,
    accessibility_label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    chip_with_accessibility(
        ui,
        width,
        Some(icon),
        "",
        accessibility_label,
        enabled,
        active,
    )
}

#[allow(clippy::too_many_arguments)]
// Visual and semantic labels stay separate so icon chips are never anonymous.
fn chip_with_accessibility(
    ui: &mut egui::Ui,
    width: f32,
    icon: Option<AppIcon>,
    label: &str,
    accessibility_label: &str,
    enabled: bool,
    active: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT), sense)
        })
        .inner;
    let ink = if enabled {
        if active {
            ui_theme::ThemeTokens::from_ui(ui).accent()
        } else {
            ui_theme::ThemeTokens::from_ui(ui).text()
        }
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    if enabled && active {
        painter.rect_filled(rect, CHIP_ROUNDING, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.16));
    } else if enabled && response.hovered() {
        painter.rect_filled(rect, CHIP_ROUNDING, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.08));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CHIP_ROUNDING,
            egui::Stroke::new(1.2_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        rect,
        CHIP_ROUNDING,
        egui::Stroke::new(
            1.0_f32,
            ink.gamma_multiply(if active { 0.70 } else { 0.30 }),
        ),
        egui::StrokeKind::Middle,
    );
    let font = egui::FontId::proportional(11.5);
    match (icon, label.is_empty()) {
        (Some(icon), true) => {
            let glyph = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0));
            crate::ui::icons::paint(painter, glyph, icon, ink);
        }
        (Some(icon), false) => {
            let text_width = painter
                .layout_no_wrap(label.to_owned(), font.clone(), ink)
                .rect
                .width();
            let glyph_side = 15.0;
            let block = glyph_side + 5.0 + text_width;
            let left = rect.center().x - block / 2.0;
            let glyph = egui::Rect::from_center_size(
                egui::pos2(left + glyph_side / 2.0, rect.center().y),
                egui::Vec2::splat(glyph_side),
            );
            crate::ui::icons::paint(painter, glyph, icon, ink);
            painter.text(
                egui::pos2(glyph.right() + 5.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                ink,
            );
        }
        (None, _) => {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, ink);
        }
    }
    crate::ui::accessibility::button(&response, accessibility_label, enabled, Some(active));
    response
}

/// A full-width fit button: glyph, then label.
// The button geometry and labels are independent inputs.
#[expect(clippy::too_many_arguments)]
fn fit_button(
    ui: &mut egui::Ui,
    width: f32,
    icon: AppIcon,
    label: &str,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui
        .add_enabled_ui(enabled, |ui| {
            ui.allocate_exact_size(egui::vec2(width, FIT_BUTTON_HEIGHT), sense)
        })
        .inner;
    let ink = if enabled {
        if primary {
            ui_theme::ThemeTokens::from_ui(ui).accent()
        } else {
            ui_theme::ThemeTokens::from_ui(ui).text()
        }
    } else {
        ui.visuals().weak_text_color()
    };
    let painter = ui.painter();
    if enabled && primary {
        painter.rect_filled(rect, CHIP_ROUNDING, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.14));
    }
    if enabled && response.hovered() {
        painter.rect_filled(rect, CHIP_ROUNDING, ui_theme::ThemeTokens::from_ui(ui).accent().gamma_multiply(0.10));
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            CHIP_ROUNDING,
            egui::Stroke::new(1.2_f32, ui_theme::ThemeTokens::from_ui(ui).accent()),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_stroke(
        rect,
        CHIP_ROUNDING,
        egui::Stroke::new(
            1.0_f32,
            ink.gamma_multiply(if primary { 0.75 } else { 0.35 }),
        ),
        egui::StrokeKind::Middle,
    );
    let glyph = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 21.0, rect.center().y),
        egui::Vec2::splat(17.0),
    );
    crate::ui::icons::paint(painter, glyph, icon, ink);
    painter.text(
        egui::pos2(glyph.right() + 9.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(if primary { 13.0 } else { 12.0 }),
        ink,
    );
    crate::ui::accessibility::button(&response, label, enabled, None);
    response
}

/// A tall commit button.
fn tall_button(ui: &mut egui::Ui, width: f32, label: &str, primary: bool) -> egui::Response {
    if primary {
        let button = egui::Button::new(
            egui::RichText::new(label)
                .size(12.5)
                .strong()
                .color(ui_theme::ThemeTokens::from_ui(ui).on_accent()),
        )
        .fill(ui_theme::ThemeTokens::from_ui(ui).accent())
        .corner_radius(CHIP_ROUNDING);
        ui.add(button.min_size(egui::vec2(width, 28.0)))
    } else {
        let text = egui::RichText::new(label)
            .size(12.5)
            .color(ui_theme::ThemeTokens::from_ui(ui).text());
        ui.add(egui::Button::new(text).min_size(egui::vec2(width, 28.0)))
    }
}

#[cfg(test)]
mod tests;
