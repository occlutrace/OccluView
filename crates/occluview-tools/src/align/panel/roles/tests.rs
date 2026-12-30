use eframe::egui;

use super::AlignRoles;

fn test_locale() -> crate::i18n::LocaleManager {
    crate::i18n::LocaleManager::for_tests()
}

fn roles(implied: bool) -> AlignRoles {
    AlignRoles {
        moving: "lower.stl".to_owned(),
        fixed: "upper.stl".to_owned(),
        implied,
    }
}

#[test]
fn the_row_names_the_scan_that_moves_first() {
    // Names interpolate as data with Fluent bidi isolation marks.
    assert_eq!(
        roles(false).sentence(&test_locale()),
        "\u{2068}lower.stl\u{2069} → \u{2068}upper.stl\u{2069}"
    );
    assert!(roles(false).hint(&test_locale()).contains("lower.stl"));
    assert!(roles(false).hint(&test_locale()).contains("moves"));
}

#[test]
fn a_guess_admits_to_being_one() {
    let guessed = roles(true).sentence(&test_locale());
    assert!(
        guessed.contains("guess"),
        "the operator has to be told this is not their choice yet, got {guessed}"
    );
    assert!(
        roles(true)
            .hint(&test_locale())
            .contains("first click decides")
    );
}

fn painted_swap_label_rect(
    shapes: &[egui::epaint::ClippedShape],
    needle: &str,
) -> Option<egui::Rect> {
    fn walk(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Rect> {
        match shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == needle => {
                Some(text.visual_bounding_rect())
            }
            egui::epaint::Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, needle)),
            _ => None,
        }
    }
    shapes.iter().find_map(|shape| walk(&shape.shape, needle))
}

/// The chip centres its glyph, gap and label inside a fixed 62 px button. Spanish
/// "Intercambiar" needs 15 + 5 + about 55 px, so the label has to paint within the
/// button's right edge rather than spilling over the role sentence or window clip.
#[test]
fn swap_label_fits_its_button_in_spanish() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = crate::i18n::LocaleManager::for_tests_in(&["es"]);
    let label = locale.tr(crate::i18n::message_id!("align-pair-swap"));
    let roles = AlignRoles {
        moving: "a.stl".to_owned(),
        fixed: "b.stl".to_owned(),
        implied: false,
    };
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(296.0, 120.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.set_width(296.0);
            let _ = super::show(ui, Some(&roles), true, &locale);
        },
    );
    output.textures_delta.clear();
    let bounds = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("the role row must reach AccessKit")
        .nodes
        .iter()
        .find_map(|(_, node)| {
            if node.label() == Some(label.as_str()) {
                node.bounds()
            } else {
                None
            }
        })
        .expect("the swap chip must be an accessible button");
    let painted =
        painted_swap_label_rect(&output.shapes, &label).expect("the swap label must be painted");
    assert!(
        f64::from(painted.max.x) <= bounds.x1 + 0.01,
        "swap label {label:?} spills out of its button: text ends at {}, button at {}",
        painted.max.x,
        bounds.x1
    );
}
