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
        moving_tint: egui::Color32::from_rgb(120, 180, 220),
        fixed_tint: egui::Color32::from_rgb(230, 200, 150),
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

/// Every text the row painted, with the box it covered.
fn painted_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
    shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => {
                Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
            }
            _ => None,
        })
        .collect()
}

/// Long scan names are cut in the middle so both chips stay readable and the
/// end that tells two files apart survives.
#[test]
fn long_names_stay_inside_their_chips() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let locale = test_locale();
    let row = AlignRoles {
        moving: "2024-11-02 case upper jaw scan moving.stl".to_owned(),
        fixed: "2024-11-02 case upper jaw scan fixed.stl".to_owned(),
        ..roles(false)
    };
    let width = 268.0;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 120.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.set_width(width);
            let _ = super::show(ui, Some(&row), true, &locale);
        },
    );
    output.textures_delta.clear();

    let texts = painted_texts(&output.shapes);
    assert_eq!(texts.len(), 2, "one name per chip: {texts:?}");
    assert!(texts[0].0.ends_with("moving.stl"), "{texts:?}");
    assert!(texts[1].0.ends_with("fixed.stl"), "{texts:?}");
    assert!(texts[0].1.max.x <= texts[1].1.min.x, "{texts:?}");
    let label = locale.tr(crate::i18n::message_id!("align-pair-swap"));
    let update = output
        .platform_output
        .accesskit_update
        .expect("the role row must reach AccessKit");
    assert!(
        update
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some(label.as_str())),
        "the chips must be one button named for the swap"
    );
}
