//! Pointer readout for contact-field values.

use eframe::egui;
use occluview_contact::{
    ContactLengthUnit, ContactReading, ContactReadingKind, ContactScale, format_contact_value_in,
    rounds_to_zero,
};

use super::{SceneContext, contact_readout_text};
use crate::app::state_tool::ContactProbe;
use crate::contact::{field_value_at, reading_of};
use crate::ui::{accessibility, theme};

/// Horizontal offset of the contact readout from the pointer in points.
const READOUT_OFFSET: f32 = 14.0;

/// Distance one arrow key press moves the keyboard probe point, in points.
const PROBE_KEY_STEP_POINTS: f32 = theme::metrics::SPACE_L;

/// Opacity of the hover readout background.
const READOUT_BACKGROUND_OPACITY: f32 = 0.94;

impl SceneContext<'_> {
    /// Paints the blended field value under the pointer, or nothing over UI or during a gesture.
    pub(in crate::app) fn show_contact_hover(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        ctx: &egui::Context,
    ) {
        if !self.tools.contacts.is_open() || self.tools.contacts.fields().is_empty() {
            return;
        }
        let keyboard_point = self
            .tools
            .contact_probe_cursor
            .filter(|pos| response.rect.contains(*pos));
        let pointer = ctx
            .input(|input| input.pointer.hover_pos())
            .filter(|pos| response.rect.contains(*pos));
        let Some(position) = keyboard_point.or(pointer) else {
            return;
        };
        if !self.pointer_on_bare_viewport(ctx, response.rect, position) {
            return;
        }
        if keyboard_point.is_none() && ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let Some(probe) = self.contact_probe_at(response.rect, position) else {
            return;
        };
        let Some((reading, signed_mm)) = self.contact_reading_at(&probe) else {
            return;
        };
        let accent = readout_accent(self.tools.contacts.scale(), signed_mm);
        let id = ui.id().with((self.scene_key, "contact-hover-readout"));
        paint_readout(
            ui,
            Readout {
                id,
                pointer: position,
                viewport: response.rect,
                locale: &self.ui.locale,
                reading,
                accent,
                unit: super::contact_length_unit(self.persistence.settings.unit_display),
            },
        );
    }

    pub(in crate::app) fn show_contact_probe(&self, ui: &mut egui::Ui, viewport: egui::Rect) {
        let Some(probe) = self.tools.contact_probe else {
            return;
        };
        let Some(camera) = self.render.camera else {
            return;
        };
        let Some((pointer, _)) =
            crate::viewer::project_world_to_viewport(&camera, viewport, probe.point)
        else {
            return;
        };
        let Some((reading, signed_mm)) = self.contact_reading_at(&probe) else {
            return;
        };
        let accent = readout_accent(self.tools.contacts.scale(), signed_mm);
        let id = ui.id().with((self.scene_key, "contact-pinned-readout"));
        paint_readout(
            ui,
            Readout {
                id,
                pointer,
                viewport,
                locale: &self.ui.locale,
                reading,
                accent,
                unit: super::contact_length_unit(self.persistence.settings.unit_display),
            },
        );
    }

    pub(in crate::app) fn handle_contact_probe_key(
        &mut self,
        ctx: &egui::Context,
        viewport: egui::Rect,
    ) {
        if !self.tools.contacts.is_open()
            || self.ui.modal_dialog_open()
            || self.tools.bridge_split_active()
            || ctx.egui_wants_keyboard_input()
        {
            return;
        }
        if pointer_moved(ctx) {
            self.tools.contact_probe_cursor = None;
        }
        let pointer_in_viewport = ctx
            .input(|input| input.pointer.latest_pos())
            .filter(|pos| viewport.contains(*pos));
        self.nudge_contact_probe_cursor(ctx, viewport, pointer_in_viewport);
        if !ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::P)) {
            return;
        }
        let pinned = self
            .tools
            .contact_probe
            .filter(|probe| self.contact_reading_at(probe).is_some());
        if pinned.is_some() {
            self.tools.contact_probe = None;
        } else {
            let position = match self.tools.contact_probe_cursor {
                Some(cursor) => cursor,
                None => pointer_in_viewport.unwrap_or_else(|| self.keyboard_probe_point(viewport)),
            };
            match self.contact_probe_at(viewport, position) {
                Some(probe) => self.tools.contact_probe = Some(probe),
                None => {
                    self.scene_ui.status_message = Some(
                        self.ui
                            .locale
                            .tr(crate::i18n::message_id!("contact-probe-none")),
                    );
                }
            }
        }
        ctx.request_repaint();
    }

    fn keyboard_probe_point(&mut self, viewport: egui::Rect) -> egui::Pos2 {
        let point = self
            .tools
            .contact_probe_cursor
            .unwrap_or_else(|| viewport.center());
        let point = clamp_to_viewport(viewport, point);
        self.tools.contact_probe_cursor = Some(point);
        point
    }

    fn nudge_contact_probe_cursor(
        &mut self,
        ctx: &egui::Context,
        viewport: egui::Rect,
        pointer: Option<egui::Pos2>,
    ) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mut delta = egui::Vec2::ZERO;
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
            delta.x -= PROBE_KEY_STEP_POINTS;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
            delta.x += PROBE_KEY_STEP_POINTS;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
            delta.y -= PROBE_KEY_STEP_POINTS;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
            delta.y += PROBE_KEY_STEP_POINTS;
        }
        if delta == egui::Vec2::ZERO {
            return;
        }
        let start = self.tools.contact_probe_cursor.unwrap_or_else(|| {
            clamp_to_viewport(viewport, pointer.unwrap_or_else(|| viewport.center()))
        });
        let point = clamp_to_viewport(viewport, start + delta);
        self.tools.contact_probe_cursor = Some(point);
        ctx.request_repaint();
    }

    fn contact_probe_at(&self, viewport: egui::Rect, pointer: egui::Pos2) -> Option<ContactProbe> {
        let pair = self.tools.contacts.pair()?;
        let (camera, scene) = (self.render.camera?, self.document.scene.as_ref()?);
        let hit = crate::viewer::pick_scene_hit(&camera, viewport, pointer, scene)?;
        if hit.layer_id != pair.subject && hit.layer_id != pair.antagonist {
            return None;
        }
        let field = self.tools.contacts.field_for(hit.layer_id)?;
        Some(ContactProbe {
            layer: hit.layer_id,
            revision: field.revision,
            triangle_index: hit.triangle_index,
            point: hit.point,
        })
    }

    fn contact_reading_at(&self, probe: &ContactProbe) -> Option<(ContactReading, f64)> {
        let scene = self.document.scene.as_ref()?;
        let entry = scene
            .meshes()
            .iter()
            .find(|entry| entry.id() == probe.layer)?;
        if !entry.visible {
            return None;
        }
        let field = self
            .tools
            .contacts
            .field_for(probe.layer)
            .filter(|field| field.revision == probe.revision)?;
        let signed_mm = field_value_at(&field.signed_mm, entry, probe.triangle_index, probe.point)?;
        reading_of(signed_mm).map(|reading| (reading, f64::from(signed_mm)))
    }
}

fn clamp_to_viewport(viewport: egui::Rect, point: egui::Pos2) -> egui::Pos2 {
    egui::pos2(
        point.x.clamp(viewport.left(), viewport.right()),
        point.y.clamp(viewport.top(), viewport.bottom()),
    )
}

/// True when the pointer changed position this frame, including its first move into the window.
fn pointer_moved(ctx: &egui::Context) -> bool {
    ctx.input(|input| {
        input.pointer.delta() != egui::Vec2::ZERO
            || input
                .raw
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::PointerMoved(_)))
    })
}

fn readout_accent(scale: ContactScale, signed_mm: f64) -> Option<egui::Color32> {
    let [red, green, blue, alpha] = scale.color_at(signed_mm);
    (alpha > 0).then(|| egui::Color32::from_rgb(red, green, blue))
}

struct Readout<'a> {
    /// Stable widget id for this chip's accessibility node.
    id: egui::Id,
    pointer: egui::Pos2,
    viewport: egui::Rect,
    locale: &'a crate::i18n::LocaleManager,
    reading: ContactReading,
    /// Ramp color; `None` outside the painted band.
    accent: Option<egui::Color32>,
    unit: ContactLengthUnit,
}

fn readout_label(locale: &crate::i18n::LocaleManager, reading: ContactReading) -> String {
    match reading.kind {
        ContactReadingKind::Penetration => {
            locale.tr(crate::i18n::message_id!("contact-readout-load"))
        }
        ContactReadingKind::Gap => locale.tr(crate::i18n::message_id!("contact-readout-gap")),
    }
}

/// Label, sign and value of a reading; the field stores gaps as positive, depth is shown with `+`.
fn readout_text(
    locale: &crate::i18n::LocaleManager,
    reading: ContactReading,
    unit: ContactLengthUnit,
) -> String {
    let sign = match reading.kind {
        ContactReadingKind::Penetration => "+",
        ContactReadingKind::Gap => "−",
    };
    let sign = if rounds_to_zero(reading.magnitude_mm, unit) {
        ""
    } else {
        sign
    };
    let label = readout_label(locale, reading);
    format!(
        "{label} {sign}{}",
        format_contact_value_in(reading.magnitude_mm, unit, &contact_readout_text(locale))
    )
}

fn paint_readout(ui: &mut egui::Ui, readout: Readout<'_>) {
    let Readout {
        id,
        pointer,
        viewport,
        locale,
        reading,
        accent,
        unit,
    } = readout;
    let label = readout_label(locale, reading);
    let value = readout_text(locale, reading, unit);

    let font = egui::FontId::proportional(theme::metrics::FONT_SMALL_PX);
    let galley =
        ui.painter()
            .layout_no_wrap(value.clone(), font, theme::ThemeTokens::from_ui(ui).text());
    let padding = egui::vec2(theme::metrics::SPACE_M, theme::metrics::SPACE_XS);
    let swatch_width = theme::metrics::SPACE_2XS;
    let swatch_gap = theme::metrics::SPACE_S;
    let size = egui::vec2(
        galley.size().x + padding.x * 2.0 + swatch_width + swatch_gap,
        galley.size().y + padding.y * 2.0,
    );
    let mut origin = egui::pos2(pointer.x + READOUT_OFFSET, pointer.y - size.y / 2.0);
    if origin.x + size.x > viewport.right() - theme::metrics::SPACE_XS {
        origin.x = pointer.x - READOUT_OFFSET - size.x;
    }
    let max_x = (viewport.right() - size.x - theme::metrics::SPACE_XS)
        .max(viewport.left() + theme::metrics::SPACE_XS);
    origin.x = origin
        .x
        .clamp(viewport.left() + theme::metrics::SPACE_XS, max_x);
    let max_y = (viewport.bottom() - size.y - theme::metrics::SPACE_XS)
        .max(viewport.top() + theme::metrics::SPACE_XS);
    origin.y = origin
        .y
        .clamp(viewport.top() + theme::metrics::SPACE_XS, max_y);
    let chip = egui::Rect::from_min_size(origin, size);
    let response = ui.interact(chip, id, egui::Sense::hover());
    accessibility::read_only_text(&response, &label, &value);

    let painter = ui.painter();
    painter.rect_filled(
        chip,
        theme::metrics::RADIUS_CELL_PX,
        theme::ThemeTokens::from_ui(ui)
            .panel_fill()
            .gamma_multiply(READOUT_BACKGROUND_OPACITY),
    );
    painter.rect_stroke(
        chip,
        theme::metrics::RADIUS_CELL_PX,
        egui::Stroke::new(1.0, theme::ThemeTokens::from_ui(ui).hairline()),
        egui::StrokeKind::Inside,
    );
    let text_left = match accent {
        Some(accent) => {
            let swatch = egui::Rect::from_min_size(
                egui::pos2(chip.left() + padding.x, chip.top() + padding.y),
                egui::vec2(swatch_width, galley.size().y),
            );
            painter.rect_filled(swatch, theme::metrics::RADIUS_MARKER_PX, accent);
            chip.left() + padding.x + swatch_width + swatch_gap
        }
        None => chip.left() + padding.x,
    };
    painter.galley(
        egui::pos2(text_left, chip.top() + padding.y),
        galley,
        theme::ThemeTokens::from_ui(ui).text(),
    );
}

#[cfg(test)]
mod tests;
