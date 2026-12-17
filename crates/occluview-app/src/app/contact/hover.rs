//! Pointer readout for contact-field values.

use eframe::egui;
use occluview_contact::{
    ContactLengthUnit, ContactReading, ContactReadingKind, ContactScale, format_contact_value_in,
};

use super::SceneContext;
use crate::contact::{field_value_at, reading_of};
use crate::ui::theme;

/// Horizontal offset of the contact readout from the pointer in points.
const READOUT_OFFSET: f32 = 14.0;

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
        let Some(pair) = self.tools.contacts.pair() else {
            return;
        };
        let Some(pointer) = ctx
            .input(|input| input.pointer.hover_pos())
            .filter(|pos| response.rect.contains(*pos))
        else {
            return;
        };
        if !self.pointer_on_bare_viewport(ctx, response.rect, pointer) {
            return;
        }
        if ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let (Some(camera), Some(scene)) = (self.render.camera, self.document.scene.as_ref()) else {
            return;
        };
        let mut nearest: Option<(f32, Option<(ContactReading, f64)>)> = None;
        for layer in [pair.subject, pair.antagonist] {
            let (Some(entry), Some(field)) = (
                scene.meshes().iter().find(|entry| entry.id() == layer),
                self.tools.contacts.field_for(layer),
            ) else {
                continue;
            };
            let Some(hit) =
                crate::viewer::pick_layer_hit(&camera, response.rect, pointer, scene, layer)
            else {
                continue;
            };
            if nearest
                .as_ref()
                .is_some_and(|(distance, _)| hit.distance >= *distance)
            {
                continue;
            }
            let read = field_value_at(&field.signed_mm, entry, hit.triangle_index, hit.point)
                .and_then(|signed_mm| {
                    reading_of(signed_mm).map(|reading| (reading, f64::from(signed_mm)))
                });
            nearest = Some((hit.distance, read));
        }
        let Some((_, Some((reading, signed_mm)))) = nearest else {
            return;
        };
        let accent = readout_accent(self.tools.contacts.scale(), signed_mm);
        paint_readout(
            ui,
            Readout {
                pointer,
                viewport: response.rect,
                locale: &self.ui.locale,
                reading,
                accent,
                unit: super::contact_length_unit(self.persistence.settings.unit_display),
            },
        );
    }
}

fn readout_accent(scale: ContactScale, signed_mm: f64) -> Option<egui::Color32> {
    let [red, green, blue, alpha] = scale.color_at(signed_mm);
    (alpha > 0).then(|| egui::Color32::from_rgb(red, green, blue))
}

struct Readout<'a> {
    pointer: egui::Pos2,
    viewport: egui::Rect,
    locale: &'a crate::i18n::LocaleManager,
    reading: ContactReading,
    /// Ramp color; `None` outside the painted band.
    accent: Option<egui::Color32>,
    unit: ContactLengthUnit,
}

fn paint_readout(ui: &mut egui::Ui, readout: Readout<'_>) {
    let Readout {
        pointer,
        viewport,
        locale,
        reading,
        accent,
        unit,
    } = readout;
    // Displayed sign marks depth; the field stores gaps as positive.
    let sign = match reading.kind {
        ContactReadingKind::Penetration => "+",
        ContactReadingKind::Gap => "−",
    };
    let label = match reading.kind {
        ContactReadingKind::Penetration => {
            locale.tr(crate::i18n::message_id!("contact-readout-load"))
        }
        ContactReadingKind::Gap => locale.tr(crate::i18n::message_id!("contact-readout-gap")),
    };
    let value = format!(
        "{label} {sign}{}",
        format_contact_value_in(reading.magnitude_mm, unit)
    );

    let font = egui::FontId::proportional(theme::metrics::FONT_SMALL_PX);
    let galley = ui
        .painter()
        .layout_no_wrap(value, font, theme::ThemeTokens::from_ui(ui).text());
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
mod tests {
    use super::*;
    use occluview_contact::TIGHTNESS;

    #[test]
    fn readout_accent_is_absent_at_the_unpainted_far_edge() {
        let scale = ContactScale::new(&TIGHTNESS, TIGHTNESS.load_mm);
        let far = TIGHTNESS.paint_far_mm;
        assert_eq!(
            scale.color_at(far)[3],
            0,
            "fixture: zero ramp alpha at the far edge"
        );
        assert!(
            readout_accent(scale, far).is_none(),
            "a value with zero ramp opacity must not paint a black swatch"
        );
    }
}
