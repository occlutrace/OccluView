//! Spanish and French catalog checks.

use occluview_i18n::{Catalog, args, plural_args};

use super::assert_off_state_is_translated;
use super::mentions_word;
use super::strip_bidi_isolation;

#[test]
fn catalogs_translate_the_off_state() {
    for (tag, translated) in [("es", "desactivad"), ("fr", "désactiv")] {
        assert_off_state_is_translated(tag, translated);
    }
}

#[test]
fn localized_catalogs_name_localized_controls() {
    let ids = [
        "align-map-requires-refine",
        "align-status-measure-unavailable",
        "align-status-aligned",
        "align-status-refined",
        "sculpt-failure-worker-state-poisoned",
    ];
    for (tag, fit, sculpt) in [
        ("es", "Ajuste fino", "Esculpido"),
        ("fr", "Ajustement fin", "Sculpture"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in ids {
            let text = catalog.text(id).expect("message is present");
            assert!(!text.contains("Best fit"), "{tag} {id}: {text}");
            assert!(!mentions_word(&text, "Sculpt"), "{tag} {id}: {text}");
        }
        for id in [
            "align-map-requires-refine",
            "align-status-measure-unavailable",
            "align-status-aligned",
        ] {
            let text = catalog.text(id).expect("message is present");
            assert!(text.contains(fit), "{tag} {id}: {text}");
        }
        let refined = catalog
            .text("align-status-refined")
            .expect("message is present");
        assert!(refined.contains(fit), "{tag}: {refined}");
        let sculpt_failure = catalog
            .text("sculpt-failure-worker-state-poisoned")
            .expect("message is present");
        assert!(sculpt_failure.contains(sculpt), "{tag}: {sculpt_failure}");
    }
}

#[test]
fn refine_hint_describes_refining_the_current_pose() {
    for tag in ["es", "fr"] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("align-fit-refine-hint")
            .expect("message is present");
        assert!(text.contains("pose"), "{tag}: {text}");
        assert!(!text.contains("modelo original"), "{tag}: {text}");
        assert!(!text.contains("modèle initial"), "{tag}: {text}");
    }
}

#[test]
fn localized_ui_scale_uses_a_decimal_comma() {
    for tag in ["es", "fr"] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("settings-scale-hint")
            .expect("message is present");
        assert!(text.contains("1,0"), "{tag}: {text}");
        assert!(!text.contains("1.0"), "{tag}: {text}");
    }
}

#[test]
fn cut_to_new_layer_status_names_a_new_layer() {
    let spanish = Catalog::build("es")
        .expect("es catalog builds")
        .text("batchedit-cut")
        .expect("message is present");
    assert!(spanish.contains("a una nueva capa"), "{spanish}");
    let french = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("batchedit-cut")
        .expect("message is present");
    assert!(french.contains("vers un nouveau calque"), "{french}");
}

#[test]
fn lasso_armed_hint_names_the_start_click() {
    let spanish = Catalog::build("es")
        .expect("es catalog builds")
        .text("sculpt-lasso-armed")
        .expect("message is present");
    assert!(spanish.contains("clic en el punto inicial"), "{spanish}");
    let french = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("sculpt-lasso-armed")
        .expect("message is present");
    assert!(french.contains("clic sur le point de départ"), "{french}");
}

#[test]
fn cut_hints_name_the_mesh_editing_and_cut_view_labels() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let blocked = spanish
        .text("cut-blocked-by-edit")
        .expect("message is present");
    assert!(blocked.contains("edición de mallas"), "{blocked}");
    let unavailable = spanish
        .text("toolbar-cut-unavailable")
        .expect("message is present");
    assert!(blocked.contains("vista de corte"), "{blocked}");
    assert!(unavailable.contains("vista de corte"), "{unavailable}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let blocked = french
        .text("cut-blocked-by-edit")
        .expect("message is present");
    assert!(blocked.contains("édition de maillages"), "{blocked}");
    assert!(blocked.contains("vue en coupe"), "{blocked}");
    let unavailable = french
        .text("toolbar-cut-unavailable")
        .expect("message is present");
    assert!(unavailable.contains("vue en coupe"), "{unavailable}");
}

#[test]
fn repair_toast_names_the_degenerate_face() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let one = strip_bidi_isolation(
        spanish
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 1)])),
            )
            .expect("message is present"),
    );
    assert!(one.contains("eliminada 1 cara degenerada"), "{one}");
    let other = strip_bidi_isolation(
        spanish
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 3)])),
            )
            .expect("message is present"),
    );
    assert!(other.contains("eliminadas 3 caras degeneradas"), "{other}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let one = strip_bidi_isolation(
        french
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 1)])),
            )
            .expect("message is present"),
    );
    assert!(one.contains("supprimée 1 face dégénérée"), "{one}");
    let other = strip_bidi_isolation(
        french
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 3)])),
            )
            .expect("message is present"),
    );
    assert!(other.contains("supprimées 3 faces dégénérées"), "{other}");
}

#[test]
fn locked_status_names_the_snapshot_limit() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let french = Catalog::build("fr").expect("fr catalog builds");
    for id in [
        "edit-locked-status",
        "sculpt-applied-locked",
        "bridge-complete-locked",
    ] {
        let status = args(&[("status", "S")]);
        let text = spanish
            .format(id, Some(&status))
            .expect("message is present");
        assert!(
            text.contains("instantánea demasiado grande"),
            "{id}: {text}"
        );
        let text = french
            .format(id, Some(&status))
            .expect("message is present");
        assert!(text.contains("instantané trop volumineux"), "{id}: {text}");
    }
}

#[test]
fn align_failure_names_the_heatmap() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let text = spanish
        .text("align-fail-unobservable")
        .expect("message is present");
    assert!(text.contains("mapa de calor"), "{text}");
    assert!(!text.contains("mapa de desviación"), "{text}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let text = french
        .text("align-fail-unobservable")
        .expect("message is present");
    assert!(text.contains("carte de chaleur"), "{text}");
    assert!(!text.contains("carte d’écart"), "{text}");
}

#[test]
fn render_failure_summary_reports_an_unrendered_view() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let text = spanish
        .text("render-failed-summary")
        .expect("message is present");
    assert!(text.contains("la vista no se pudo renderizar"), "{text}");
    assert!(!text.contains("no renderiza"), "{text}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let text = french
        .text("render-failed-summary")
        .expect("message is present");
    assert!(text.contains("le rendu de la vue a échoué"), "{text}");
    assert!(!text.contains("viewport"), "{text}");
}

#[test]
fn gpu_failure_summary_reports_a_problem_while_drawing() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let text = spanish
        .text("gpu-failed-summary")
        .expect("message is present");
    assert!(text.contains("reportó un problema al dibujar"), "{text}");
    assert!(!text.contains("falló dibujando"), "{text}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let text = french
        .text("gpu-failed-summary")
        .expect("message is present");
    assert!(
        text.contains("a signalé un problème pendant le dessin"),
        "{text}"
    );
    assert!(!text.contains("a raté le dessin"), "{text}");
}

#[test]
fn refine_remeasure_status_names_the_refine_control() {
    let reason = [("reason", "R")];
    let spanish = Catalog::build("es")
        .expect("es catalog builds")
        .format("align-status-remeasure", Some(&args(&reason)))
        .expect("message is present");
    assert!(spanish.contains("ejecuta Ajuste fino"), "{spanish}");
    assert!(!spanish.contains("el ajuste fino"), "{spanish}");
    let french = Catalog::build("fr")
        .expect("fr catalog builds")
        .format("align-status-remeasure", Some(&args(&reason)))
        .expect("message is present");
    assert!(french.contains("relancer Ajustement fin"), "{french}");
    assert!(!french.contains("l’ajustement fin"), "{french}");
}

#[test]
fn settings_changed_status_uses_the_localized_matching_term() {
    for (tag, term) in [("es", "coincidencia"), ("fr", "correspondance")] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let text = catalog
            .text("align-status-settings-changed")
            .expect("message is present");
        let lower = text.to_lowercase();
        assert!(lower.contains(term), "{tag}: {text}");
        assert!(!lower.contains("matching"), "{tag}: {text}");
    }
}

#[test]
fn spanish_and_french_repair_limit_includes_the_boundary() {
    for (tag, exclusive) in [
        ("es", "menores que este perímetro"),
        ("fr", "sous ce périmètre"),
    ] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("meshedit-limit-checkbox-hint")
            .expect("message is present");
        assert!(
            !text.contains(exclusive),
            "{tag}: hint excludes the boundary: {text}"
        );
    }
}
