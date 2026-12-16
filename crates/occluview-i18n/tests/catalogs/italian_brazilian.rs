//! Italian catalog with a Brazilian Portuguese locale check.

use occluview_i18n::{Catalog, args, plural_args};

use super::assert_off_state_is_translated;
use super::mentions_word;
use super::strip_bidi_isolation;

mod terms;

#[test]
fn italian_and_brazilian_refine_hint_describes_the_current_pose() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-fit-refine-hint")
        .expect("message is present");
    assert!(italian.contains("posa"), "{italian}");
    assert!(
        italian.contains("superfici corrispondenti vicine"),
        "{italian}"
    );
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("align-fit-refine-hint")
        .expect("message is present");
    assert!(brazilian.contains("pose"), "{brazilian}");
    assert!(
        brazilian.contains("superfícies correspondentes próximas"),
        "{brazilian}"
    );
    for text in [italian, brazilian] {
        assert!(!text.contains("modello originale"), "{text}");
        assert!(!text.contains("modelo original"), "{text}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_name_the_refine_control() {
    for (tag, control, refined) in [
        ("it", "Matching preciso", "Matching preciso pronto"),
        ("pt-BR", "Ajuste fino", "Ajuste fino pronto"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in [
            "align-map-requires-refine",
            "align-status-measure-unavailable",
            "align-status-aligned",
            "align-status-refined",
        ] {
            let text = catalog.text(id).expect("message is present");
            assert!(!text.contains("Best fit"), "{tag} {id}: {text}");
            assert!(text.contains(control), "{tag} {id}: {text}");
        }
        let text = catalog
            .text("align-status-refined")
            .expect("message is present");
        assert_eq!(text, refined, "{tag}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_name_the_sculpt_tool() {
    for (tag, restart) in [
        ("it", "riavvia Scultura"),
        ("pt-BR", "reinicie a Escultura"),
    ] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("sculpt-failure-worker-state-poisoned")
            .expect("message is present");
        assert!(!text.contains("Sculpt"), "{tag}: {text}");
        assert!(text.contains(restart), "{tag}: {text}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_name_a_scan_consistently() {
    let name = [("name", "Layer")];
    for tag in ["it", "pt-BR"] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let ids = [
            "align-brush-both-hint",
            "align-mask-fit-nowhere-report-one",
            "contact-antagonist-pick-hint",
        ];
        for id in ids {
            let text = catalog
                .format(id, Some(&args(&name)))
                .expect("message is present");
            let lower = text.to_lowercase();
            assert!(
                !mentions_word(&lower, "scan") && !mentions_word(&lower, "scans"),
                "{tag} {id}: {text}"
            );
            assert!(!lower.contains("digitaliza"), "{tag} {id}: {text}");
            let names_a_scan = if tag == "it" {
                lower.contains("scansioni") || lower.contains("scansione")
            } else {
                lower.contains("escaneamento")
            };
            assert!(names_a_scan, "{tag} {id}: {text}");
        }
    }
}

#[test]
fn italian_and_brazilian_repair_limit_includes_the_boundary() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("meshedit-limit-checkbox-hint")
        .expect("message is present");
    assert!(italian.contains("fino a questo valore"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("meshedit-limit-checkbox-hint")
        .expect("message is present");
    assert!(brazilian.contains("até este valor"), "{brazilian}");
    for text in [italian, brazilian] {
        assert!(!text.contains("sotto questo perimetro"), "{text}");
        assert!(!text.contains("menores que este perímetro"), "{text}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_translate_the_off_state() {
    for (tag, translated) in [("it", "disattivat"), ("pt-BR", "desativad")] {
        assert_off_state_is_translated(tag, translated);
    }
}

#[test]
fn italian_and_brazilian_lasso_hint_names_the_start_click() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("sculpt-lasso-armed")
        .expect("message is present");
    assert!(italian.contains("clic sul punto di partenza"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("sculpt-lasso-armed")
        .expect("message is present");
    assert!(brazilian.contains("clique no início"), "{brazilian}");
}

#[test]
fn italian_and_brazilian_contact_copy_names_depth_not_load() {
    for (tag, depth, red) in [
        ("it", "profondità", "rosso"),
        ("pt-BR", "profundidade", "vermelho"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for (id, expected) in [
            ("contact-mode-approach-hint", depth),
            ("contact-load-label", red),
            ("contact-load-hint", red),
            ("contact-readout-load", depth),
            ("help-hintline-contacts", red),
            (
                "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
                red,
            ),
        ] {
            let text = catalog.text(id).expect("message is present").to_lowercase();
            assert!(text.contains(expected), "{tag} {id}: {text}");
            for banned in ["carico", "carga", "load"] {
                assert!(!text.contains(banned), "{tag} {id}: {text}");
            }
        }
    }
}

#[test]
fn italian_and_brazilian_ui_scale_use_a_decimal_comma() {
    for tag in ["it", "pt-BR"] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("settings-scale-hint")
            .expect("message is present");
        assert!(text.contains("1,0"), "{tag}: {text}");
        assert!(!text.contains("1.0"), "{tag}: {text}");
    }
}

#[test]
fn italian_and_brazilian_name_the_wireframe_consistently() {
    for tag in ["it", "pt-BR"] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in [
            "layer-menu-hide-wireframe",
            "layer-menu-show-wireframe",
            "help-hint-layers-preview-toggle-preview-wireframe",
            "shell-preview-wireframe",
        ] {
            let text = catalog.text(id).expect("message is present");
            assert!(
                text.to_lowercase().contains("wireframe"),
                "{tag} {id}: {text}"
            );
            if id == "shell-preview-wireframe" {
                assert!(
                    !text.to_lowercase().contains("reticolo"),
                    "{tag} {id}: {text}"
                );
                assert!(
                    !text.to_lowercase().contains("estrutura de arame"),
                    "{tag} {id}: {text}"
                );
            }
        }
    }
}

#[test]
fn italian_and_brazilian_align_failure_names_the_heatmap() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-fail-unobservable")
        .expect("message is present");
    assert!(italian.contains("mappa di calore"), "{italian}");
    assert!(!italian.contains("scostamenti"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("align-fail-unobservable")
        .expect("message is present");
    assert!(brazilian.contains("mapa de calor"), "{brazilian}");
    assert!(!brazilian.contains("desvios"), "{brazilian}");
}

#[test]
fn italian_and_brazilian_repair_toast_names_the_degenerate_face() {
    for (tag, one_expected, other_expected) in [
        ("it", "faccia degenere", "facce degeneri"),
        ("pt-BR", "face degenerada", "faces degeneradas"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let one = catalog
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 1)])),
            )
            .expect("message is present");
        assert!(one.contains(one_expected), "{tag}: {one}");
        let other = catalog
            .format(
                "repair-toast-slivers",
                Some(&plural_args(&[], &[("count", 3)])),
            )
            .expect("message is present");
        assert!(other.contains(other_expected), "{tag}: {other}");
    }
}

#[test]
fn italian_and_brazilian_sculpt_add_remove_hint_names_the_material() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("meshedit-sculpt-addremove-hint")
        .expect("message is present");
    assert!(italian.contains("materiale"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("meshedit-sculpt-addremove-hint")
        .expect("message is present");
    assert!(brazilian.contains("material"), "{brazilian}");
}

#[test]
fn italian_and_brazilian_remeasure_status_names_the_refine_control() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .format("align-status-remeasure", Some(&args(&[("reason", "R")])))
        .expect("message is present");
    assert!(italian.contains("Matching preciso"), "{italian}");
    assert!(!italian.contains("il matching"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .format("align-status-remeasure", Some(&args(&[("reason", "R")])))
        .expect("message is present");
    assert!(brazilian.contains("Ajuste fino"), "{brazilian}");
    assert!(!brazilian.contains("o ajuste fino"), "{brazilian}");
}

#[test]
fn italian_and_brazilian_markings_dropped_names_the_painting() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-markings-dropped")
        .expect("message is present");
    assert!(
        italian.contains("da quando sono state dipinte"),
        "{italian}"
    );
    assert!(!italian.contains("cambiata dopo"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("align-markings-dropped")
        .expect("message is present");
    assert!(
        brazilian.contains("desde que foram pintadas"),
        "{brazilian}"
    );
    assert!(!brazilian.contains("mudou depois"), "{brazilian}");
}

#[test]
fn italian_and_brazilian_selection_split_count_names_parts() {
    let fields = [("parts", "261"), ("layer", "L")];
    let italian = strip_bidi_isolation(
        Catalog::build("it")
            .expect("it catalog builds")
            .format("select-splits", Some(&args(&fields)))
            .expect("message is present"),
    );
    assert!(italian.contains("in 261 parti"), "{italian}");
    assert!(!italian.contains("261 —"), "{italian}");
    let brazilian = strip_bidi_isolation(
        Catalog::build("pt-BR")
            .expect("pt-BR catalog builds")
            .format("select-splits", Some(&args(&fields)))
            .expect("message is present"),
    );
    assert!(brazilian.contains("em 261 partes"), "{brazilian}");
    assert!(!brazilian.contains("261 —"), "{brazilian}");
}
