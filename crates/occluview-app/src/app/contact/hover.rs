//! Pointer readout for values on the current contact fields.

use eframe::egui;
use occluview_contact::{
    format_contact_value_in, ContactLengthUnit, ContactReading, ContactReadingKind, ContactScale,
};

use super::SceneContext;
use crate::contact::{field_value_at, reading_of};
use crate::ui::ui_theme;

const READOUT_OFFSET: f32 = 14.0;

impl SceneContext<'_> {
    /// Paints the field value under the pointer, blended from the hit triangle's
    /// corner readings, with the ramp color at that value. Draws nothing while a
    /// pointer button is held, outside the viewport, or over an unmeasured triangle.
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
        // The strip and details popover cover the viewport; a readout under them
        // would name a value the operator cannot see.
        let over_panel = super::occupied_contact_bar_rect(ctx, self.scene_key)
            .is_some_and(|rect| rect.contains(pointer))
            || super::occupied_contact_details_rect(ctx, self.scene_key)
                .is_some_and(|rect| rect.contains(pointer));
        if over_panel {
            return;
        }
        // Do not show a readout during another pointer gesture.
        if ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let (Some(camera), Some(scene)) = (self.render.camera, self.document.scene.as_ref()) else {
            return;
        };
        // Either layer can carry the readout; the first measured hit wins.
        let mut read = None;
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
            read = field_value_at(&field.signed_mm, entry, hit.triangle_index, hit.point)
                .and_then(reading_of)
                .map(|reading| (layer, reading));
            if read.is_some() {
                break;
            }
        }
        let Some((_, reading)) = read else {
            return;
        };
        let signed = match reading.kind {
            ContactReadingKind::Gap => reading.magnitude_mm,
            ContactReadingKind::Penetration => -reading.magnitude_mm,
        };
        let accent = readout_accent(self.tools.contacts.scale(), signed);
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
    /// Ramp color at this reading; `None` outside the painted band.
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
    // Displayed sign marks depth into the opposing surface; the field stores gaps as positive.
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
    // Same length unit as the ruler, thickness probe and scale bar.
    let value = format!(
        "{label} {sign}{}",
        format_contact_value_in(reading.magnitude_mm, unit)
    );

    let font = egui::FontId::proportional(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(value, font, ui_theme::ThemeTokens::from_ui(ui).text());
    let padding = egui::vec2(8.0, 5.0);
    let swatch_width = 3.0;
    let swatch_gap = 6.0;
    let size = egui::vec2(
        galley.size().x + padding.x * 2.0 + swatch_width + swatch_gap,
        galley.size().y + padding.y * 2.0,
    );
    let mut origin = egui::pos2(pointer.x + READOUT_OFFSET, pointer.y - size.y / 2.0);
    if origin.x + size.x > viewport.right() - 4.0 {
        origin.x = pointer.x - READOUT_OFFSET - size.x;
    }
    let max_x = (viewport.right() - size.x - 4.0).max(viewport.left() + 4.0);
    origin.x = origin.x.clamp(viewport.left() + 4.0, max_x);
    let max_y = (viewport.bottom() - size.y - 4.0).max(viewport.top() + 4.0);
    origin.y = origin.y.clamp(viewport.top() + 4.0, max_y);
    let chip = egui::Rect::from_min_size(origin, size);

    let painter = ui.painter();
    painter.rect_filled(
        chip,
        4.0,
        ui_theme::ThemeTokens::from_ui(ui).panel_fill().gamma_multiply(0.94),
    );
    painter.rect_stroke(
        chip,
        4.0,
        egui::Stroke::new(1.0, ui_theme::ThemeTokens::from_ui(ui).hairline()),
        egui::StrokeKind::Inside,
    );
    let text_left = match accent {
        Some(accent) => {
            let swatch = egui::Rect::from_min_size(
                egui::pos2(chip.left() + padding.x, chip.top() + padding.y),
                egui::vec2(swatch_width, galley.size().y),
            );
            painter.rect_filled(swatch, 1.5, accent);
            chip.left() + padding.x + swatch_width + swatch_gap
        }
        None => chip.left() + padding.x,
    };
    painter.galley(
        egui::pos2(text_left, chip.top() + padding.y),
        galley,
        ui_theme::ThemeTokens::from_ui(ui).text(),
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
