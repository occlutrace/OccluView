//! French catalog checks.

use occluview_i18n::{Catalog, args, embedded_source};

use super::assert_no_ascii_apostrophes;

#[test]
fn french_uses_calque_for_a_layer() {
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    for id in [
        "contact-antagonist-pick-hint",
        "layer-units-confirmed",
        "measure-units-unverified",
        "load-units-multiple",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("calque"), "{id}: {text}");
        assert!(!text.contains("couche"), "{id}: {text}");
    }
}

#[test]
fn french_messages_use_typographic_apostrophes() {
    let source = embedded_source("fr").expect("fr catalog is embedded");
    assert_no_ascii_apostrophes(source);
}

#[test]
fn french_contact_ramp_copy_names_red_not_load() {
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    for id in [
        "contact-load-label",
        "contact-load-hint",
        "help-hintline-contacts",
        "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
    ] {
        let text = catalog.text(id).expect("message is present").to_lowercase();
        assert!(text.contains("rouge"), "{id}: {text}");
        assert!(!text.contains("charge"), "{id}: {text}");
    }
    let approach = catalog
        .text("contact-mode-approach-hint")
        .expect("message is present")
        .to_lowercase();
    assert!(approach.contains("profondeur de contact"), "{approach}");
    assert!(!approach.contains("charge"), "{approach}");
    assert_eq!(
        catalog.text("contact-readout-load").as_deref(),
        Some("profondeur")
    );
}

#[test]
fn french_contact_copy_names_depth_not_force() {
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    let marks = catalog
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("profondeur de contact"), "{marks}");
    assert!(!marks.contains("intensité"), "{marks}");
    let flatten = catalog
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("répartition des profondeurs"), "{flatten}");
    assert!(!flatten.contains("forces"), "{flatten}");
}

#[test]
fn french_negative_status_lines_are_grammatical() {
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    let guessed = catalog
        .format(
            "align-pair-hint-guessed",
            Some(&args(&[("moving", "A"), ("fixed", "B")])),
        )
        .expect("message is present");
    let unchanged = catalog
        .format("edit-no-changes", Some(&args(&[("layer", "L")])))
        .expect("message is present");
    let partial = catalog
        .format(
            "holes-partial",
            Some(&args(&[("segments", "1"), ("layer", "L")])),
        )
        .expect("message is present");
    assert!(guessed.starts_with("Aucun clic"), "{guessed}");
    assert!(unchanged.starts_with("Aucun changement"), "{unchanged}");
    assert!(partial.contains("aucun trou rebouché"), "{partial}");
    for text in [guessed, unchanged, partial] {
        for wrong in ["Rien cliqu", "Rien chang", "rien rebouch"] {
            assert!(!text.contains(wrong), "{text}");
        }
    }
}

#[test]
fn french_contact_balance_area_agrees_with_surface() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("contact-stats-balance-hover")
        .expect("message is present");
    assert!(text.contains("Surface de contact divisée"), "{text}");
    assert!(!text.contains("Aire de contact divisé"), "{text}");
}

#[test]
fn french_names_the_shift_key_maj() {
    let source = embedded_source("fr").expect("fr catalog is embedded");
    for line in source.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        assert!(!line.contains("Shift"), "{line}");
    }
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    let hint = catalog
        .text("help-hintline-sculpt")
        .expect("message is present");
    assert!(hint.contains("Maj change de mode"), "{hint}");
    let smooth = catalog
        .text("sculpt-armed-smooth")
        .expect("message is present");
    assert!(smooth.contains("Maj renforce"), "{smooth}");
}

#[test]
fn french_object_hint_names_a_multipart_stl() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("meshedit-cell-object-hint")
        .expect("message is present");
    assert!(text.contains("STL composé de plusieurs parties"), "{text}");
    assert!(!text.contains("multiparties"), "{text}");
}

#[test]
fn french_hole_hint_is_a_complete_sentence() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("meshedit-cell-close-holes-hint")
        .expect("message is present");
    assert!(
        text.contains("Les bords du scan restent ouverts."),
        "{text}"
    );
    assert!(!text.contains("Bords du scan ouverts."), "{text}");
}

#[test]
fn french_about_dialog_names_graphics() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .format("about-graphics", Some(&args(&[("adapter", "GPU")])))
        .expect("message is present");
    assert!(text.contains("Graphiques"), "{text}");
    assert!(!text.contains("Graphisme"), "{text}");
}

#[test]
fn french_align_status_uses_one_phrase_for_points() {
    let catalog = Catalog::build("fr").expect("fr catalog builds");
    for id in ["align-status-aligned-points", "align-status-aligned"] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Aligné par points"), "{id}: {text}");
    }
}

#[test]
fn french_contact_details_hint_has_the_article() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("contact-details-hint")
        .expect("message is present");
    assert!(
        text.contains("la règle d’une couleur par contact"),
        "{text}"
    );
    assert!(!text.contains("la règle une couleur"), "{text}");
}

#[test]
fn french_unsaved_hint_does_not_say_cancel_cancels() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("meshedit-status-unsaved-hint")
        .expect("message is present");
    assert!(
        text.contains("Annuler abandonne les modifications"),
        "{text}"
    );
    assert!(!text.contains("Annuler annule"), "{text}");
}

#[test]
fn french_installer_verification_names_the_installer() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("update-ready-hint-windows")
        .expect("message is present");
    assert!(text.contains("Installateur vérifié"), "{text}");
    assert!(!text.contains("Programme vérifié"), "{text}");
}

#[test]
fn french_contact_marks_hint_does_not_repeat_reste() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .format("contact-mode-marks-hint", None)
        .expect("message is present");
    assert!(text.contains("le reste demeure nu"), "{text}");
    assert!(!text.contains("reste reste"), "{text}");
}

#[test]
fn french_pose_refused_status_names_a_finished_fit() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("align-status-pose-refused")
        .expect("message is present");
    assert!(text.contains("Ajustement terminé"), "{text}");
    assert!(!text.contains("Ajustement fini"), "{text}");
}
