//! German catalog checks.

use occluview_i18n::{Catalog, args, embedded_source, plural_args};

pub(super) fn german_catalog() -> Catalog {
    Catalog::build("de").expect("de catalog builds")
}

#[test]
fn german_control_modifier_is_always_strg_with_command_glyph() {
    let catalog = german_catalog();
    for id in [
        "help-hintline-align",
        "help-hint-sculpt-gentle-relax",
        "meshedit-sculpt-addremove-hint",
        "sculpt-armed-addremove",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Strg/⌘"), "{id}: {text}");
        assert!(!text.contains("Ctrl/"), "{id}: {text}");
        assert!(!text.contains("Cmd"), "{id}: {text}");
    }
}

#[test]
fn german_sculpt_error_uses_netz_with_correct_gender() {
    let text = german_catalog()
        .text("sculpt-nonuniform-scale")
        .expect("message is present");
    assert_eq!(text, "Sculpting benötigt ein gleichmäßig skaliertes Netz");
}

#[test]
fn german_ui_scale_uses_a_decimal_comma() {
    let text = german_catalog()
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("1,0"), "{text}");
    assert!(!text.contains("1.0"), "{text}");
}

#[test]
fn german_calls_a_layer_ebene() {
    let catalog = german_catalog();
    for id in [
        "layer-units-confirmed",
        "measure-units-unverified",
        "load-units-multiple",
        "contact-antagonist-pick-hint",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Ebene"), "{id}: {text}");
        assert!(!text.contains("Schicht"), "{id}: {text}");
    }
}

#[test]
fn german_align_hints_use_the_button_name() {
    let catalog = german_catalog();
    for id in [
        "align-map-requires-refine",
        "align-status-measure-unavailable",
        "align-status-aligned",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Best-Fit-Matching"), "{id}: {text}");
        assert!(!text.contains("Best fit matching"), "{id}: {text}");
    }
}

#[test]
fn german_names_the_best_fit_operation_matching() {
    let catalog = german_catalog();
    let name = [("name", "L")];
    for id in [
        "align-mask-fit-nowhere-report-one",
        "align-mask-automatic-report-one",
    ] {
        let text = catalog
            .format(id, Some(&args(&name)))
            .expect("message is present");
        assert!(text.contains("Matching"), "{id}: {text}");
    }
    for id in ["align-fit-outdated", "align-fit-unsure"] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Matching"), "{id}: {text}");
    }
    assert!(
        !embedded_source("de")
            .expect("de is embedded")
            .contains("Abgleich")
    );
}

#[test]
fn german_no_overlap_hint_names_either_surface() {
    let text = german_catalog()
        .text("contact-status-no-overlap-hint")
        .expect("message is present");
    assert!(text.contains("Auf keiner der beiden Flächen"), "{text}");
    assert!(!text.contains("Nichts auf beiden"), "{text}");
}

#[test]
fn german_refine_hint_describes_refining_the_current_pose() {
    let text = german_catalog()
        .text("align-fit-refine-hint")
        .expect("message is present");
    assert!(text.contains("aktuelle grobe Position"), "{text}");
    assert!(!text.contains("Originalmodell"), "{text}");
    assert!(!text.contains("präparierten"), "{text}");
}

#[test]
fn german_refined_status_uses_the_best_fit_control_name() {
    assert_eq!(
        german_catalog().text("align-status-refined").as_deref(),
        Some("Best-Fit-Matching bereit")
    );
}

#[test]
fn german_skipped_rim_reason_uses_the_topology_term() {
    assert_eq!(
        german_catalog().text("repair-copy-skipped-rims").as_deref(),
        Some("Ränder übersprungen (nicht einfach)")
    );
    assert!(
        !embedded_source("de")
            .expect("de catalog is embedded")
            .contains("nicht simpel")
    );
}

#[test]
fn german_max_influence_hint_is_a_complete_sentence() {
    let text = german_catalog()
        .text("align-max-influence-hint")
        .expect("message is present");
    assert_eq!(
        text,
        "Nur Oberfläche innerhalb dieser Distanz zur festen Fläche wird auf der Abweichungskarte gemessen. Ein großer Wert kann das Ergebnis verschlechtern."
    );
}

#[test]
fn german_stationary_hints_name_a_click_without_drag() {
    let catalog = german_catalog();
    for id in [
        "help-hint-navigation-open-the-layer-or-scene-menu-when-stationary",
        "help-hint-align-measure-undo-the-last-alignment-point-when-stationary",
        "help-hint-align-measure-clear-measurements-when-stationary",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("ohne Ziehen"), "{id}: {text}");
        assert!(!text.contains("ruhigem Klick"), "{id}: {text}");
    }
}

#[test]
fn german_sculpt_finishing_names_the_stroke_in_german() {
    assert_eq!(
        german_catalog().text("sculpt-finishing").as_deref(),
        Some("Strich wird fertiggestellt…")
    );
}

#[test]
fn german_smooth_shortcut_uses_the_strengthen_verb() {
    let text = german_catalog()
        .text("sculpt-armed-smooth")
        .expect("message is present");
    assert!(text.contains("Shift verstärkt die Glättung"), "{text}");
    assert!(!text.contains("forciert"), "{text}");
}

#[test]
fn german_mesh_selection_uses_netz() {
    assert_eq!(
        german_catalog()
            .text("align-brush-mesh-selection")
            .as_deref(),
        Some("Netzauswahl")
    );
}

#[test]
fn german_interactive_copy_avoids_formal_address() {
    let catalog = german_catalog();
    for id in [
        "update-save-first",
        "load-memory-budget-exceeded",
        "load-superseded-parked-open",
        "measure-line-angle-hint",
        "contact-antagonist-pick-hint",
        "load-units-unclear",
        "workspace-close-detail",
        "workspace-wait-edit",
        "workspace-wait-gesture",
        "workspace-history-order",
        "workspace-close-dialog",
        "measure-units-unverified",
        "load-units-multiple",
    ] {
        let text = if id == "load-memory-budget-exceeded" {
            catalog.format(id, Some(&args(&[("size", "1"), ("limit", "2")])))
        } else {
            catalog.text(id)
        }
        .expect("message is present");
        for formal in ["Sie ", "Ihnen", "Ihr ", "Ihre "] {
            assert!(!text.contains(formal), "{id}: {text}");
        }
    }
}

#[test]
fn german_undo_redo_copy_uses_german_terms() {
    let catalog = german_catalog();
    assert_eq!(
        catalog.text("redo-nothing").as_deref(),
        Some("Nichts zu wiederholen")
    );
    assert_eq!(
        catalog.text("meshedit-session-redo-hint").as_deref(),
        Some("Rückgängig gemachte Netzbearbeitung wiederholen (Strg+Y)")
    );
    let layer = [("layer", "L")];
    let undo = catalog
        .format("undo-unavailable", Some(&args(&layer)))
        .expect("message is present");
    assert!(undo.contains("Rückgängig nicht möglich"), "{undo}");
    let redo = catalog
        .format("redo-unavailable", Some(&args(&layer)))
        .expect("message is present");
    assert!(redo.contains("Wiederholen nicht möglich"), "{redo}");
}

#[test]
fn german_mesh_editing_section_uses_the_feature_name() {
    assert_eq!(
        german_catalog()
            .text("help-section-mesh-editing")
            .as_deref(),
        Some("Netzbearbeitung")
    );
}

#[test]
fn german_automatic_mask_report_uses_the_matching_term() {
    let text = german_catalog()
        .text("align-mask-automatic-empty")
        .expect("message is present");
    assert_eq!(
        text,
        "Überall Matching: der Bereich bedeckte den ganzen Scan, es wurde nichts ausgeschlossen"
    );
    assert!(!text.contains("zuordnen"), "{text}");
}

#[test]
fn german_align_reject_copy_uses_the_em_dash() {
    let text = german_catalog()
        .text("align-reject-inconsistent")
        .expect("message is present");
    assert!(text.contains(" — "), "{text}");
    assert!(!text.contains(" – "), "{text}");
}

#[test]
fn german_wait_load_copy_uses_imperative() {
    let text = german_catalog()
        .text("workspace-wait-load")
        .expect("message is present");
    assert_eq!(text, "Warten, bis die Szenen geladen sind.");
    assert!(!text.contains("Sie "), "{text}");
}

#[test]
fn german_sculpt_failure_copy_uses_the_sculpting_name() {
    let catalog = german_catalog();
    assert_eq!(
        catalog.text("sculpt-failed-title").as_deref(),
        Some("Sculpting fehlgeschlagen")
    );
    let poisoned = catalog
        .text("sculpt-failure-worker-state-poisoned")
        .expect("message is present");
    assert!(poisoned.contains("Sculpting neu starten"), "{poisoned}");
    assert!(!poisoned.contains("Sculpt neu starten"), "{poisoned}");
}

#[test]
fn german_sculpt_shadow_copy_uses_german_terms() {
    let catalog = german_catalog();
    for id in [
        "sculpt-failure-shadow-poisoned",
        "sculpt-failure-shadow-shape",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Sculpt-Schatten"), "{id}: {text}");
        assert!(!text.contains("Shadow"), "{id}: {text}");
    }
    let shape = catalog
        .text("sculpt-failure-shadow-shape")
        .expect("message is present");
    assert!(shape.contains("aktuellen Netz"), "{shape}");
    assert!(!shape.contains("Mesh"), "{shape}");
}

#[test]
fn german_align_worker_status_names_the_feature() {
    let text = german_catalog()
        .text("align-status-worker-unavailable")
        .expect("message is present");
    assert!(
        text.contains("Ausrichtungs-Worker angehalten — Ausrichtung neu starten"),
        "{text}"
    );
    assert!(!text.contains("Align-Worker"), "{text}");
    assert!(!text.contains("Alignment-Tool"), "{text}");
}

#[test]
fn german_alignment_status_names_the_fit_in_german() {
    let catalog = german_catalog();
    let refused = catalog
        .text("align-status-pose-refused")
        .expect("message is present");
    assert!(refused.contains("Anpassung fertig"), "{refused}");
    assert!(!refused.contains("Fit fertig"), "{refused}");
    let closed = catalog
        .text("align-session-closed-running")
        .expect("message is present");
    assert!(closed.contains("eine Anpassung lief noch"), "{closed}");
    assert!(!closed.contains("Fit lief"), "{closed}");
}

#[test]
fn german_aligned_status_uses_one_phrase_for_points() {
    let catalog = german_catalog();
    for id in ["align-status-aligned-points", "align-status-aligned"] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Nach Punkten ausgerichtet"), "{id}: {text}");
    }
    let points = catalog
        .text("align-status-aligned-points")
        .expect("message is present");
    assert!(!points.contains("Auf Punkten"), "{points}");
}

#[test]
fn german_arrow_removed_copy_keeps_one_arrow_removed() {
    let catalog = german_catalog();
    let two = catalog
        .format("align-arrow-removed", Some(&plural_args(&[], &[("n", 2)])))
        .expect("message is present");
    assert!(two.contains("Pfeil entfernt"), "{two}");
    assert!(two.contains("Paare übrig"), "{two}");
    assert!(!two.contains("Pfeile entfernt"), "{two}");
    let one = catalog
        .format("align-arrow-removed", Some(&plural_args(&[], &[("n", 1)])))
        .expect("message is present");
    assert!(one.contains("Paar übrig"), "{one}");
    assert!(!one.contains("Paare übrig"), "{one}");
}

#[test]
fn german_bridge_gap_error_uses_erhalten() {
    let text = german_catalog()
        .text("bridge-err-gap")
        .expect("message is present");
    assert!(text.contains("Spalt nicht erhalten"), "{text}");
    assert!(!text.contains("haltbar"), "{text}");
}

#[test]
fn german_bridge_invalid_settings_uses_werkzeug() {
    let text = german_catalog()
        .text("bridge-err-invalid")
        .expect("message is present");
    assert!(text.contains("Werkzeug zurücksetzen"), "{text}");
    assert!(!text.contains("Tool"), "{text}");
}
