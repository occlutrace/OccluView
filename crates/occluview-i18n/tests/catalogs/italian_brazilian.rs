use occluview_i18n::{Catalog, args, embedded_source, plural_args};

use super::assert_no_ascii_apostrophes;
use super::assert_off_state_is_translated;
use super::mentions_word;
use super::strip_bidi_isolation;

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
        let text = catalog.text("align-status-refined").expect("message is present");
        assert_eq!(text, refined, "{tag}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_name_the_sculpt_tool() {
    for (tag, restart) in [("it", "riavvia Scultura"), ("pt-BR", "reinicie a Escultura")] {
        let text = Catalog::build(tag)
            .expect("catalog builds")
            .text("sculpt-failure-worker-state-poisoned")
            .expect("message is present");
        assert!(!text.contains("Sculpt"), "{tag}: {text}");
        assert!(text.contains(restart), "{tag}: {text}");
    }
}

#[test]
fn italian_interactive_copy_uses_one_second_person_register() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    for (id, phrase) in [
        ("help-hint-align-measure-end-a-ruler-on-a-ruler-line", "termina il righello"),
        ("help-hint-align-measure-switch-between-any-angle-and-90", "Passa da angolo libero"),
        ("contact-status-needs-second-hint", "Apri la scansione antagonista"),
        ("contact-status-no-overlap-hint", "Verifica che siano in occlusione"),
        ("load-units-unclear", "verifica con una misura nota"),
        ("load-superseded-parked-open", "rispondi prima al suo avviso"),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(phrase), "{id}: {text}");
        for wrong in ["terminare", "Passare", "Aprite", "Verificate", "verifichi", "risponda"] {
            assert!(!text.contains(wrong), "{id}: {text}");
        }
    }
}

#[test]
fn italian_layer_contact_hint_uses_the_informal_register() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("layer-menu-contacts-unavailable")
        .expect("message is present");
    assert!(text.contains("mostra o apri prima"), "{text}");
    assert!(!text.contains("mostrate o aprite"), "{text}");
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
fn italian_gpu_failure_reports_a_problem_without_slang() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("gpu-failed-summary")
        .expect("message is present");
    assert!(
        text.contains("ha segnalato un problema durante il disegno"),
        "{text}"
    );
    assert!(!text.contains("toppato"), "{text}");
}

#[test]
fn brazilian_hole_hint_is_a_complete_sentence() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("meshedit-cell-close-holes-hint")
        .expect("message is present");
    assert!(text.contains("ficam abertas."), "{text}");
    assert!(!text.contains("Bordas abertas."), "{text}");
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
fn italian_messages_use_typographic_apostrophes() {
    let source = embedded_source("it").expect("it catalog is embedded");
    assert_no_ascii_apostrophes(source);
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
            let text = catalog
                .text(id)
                .expect("message is present")
                .to_lowercase();
            assert!(text.contains(expected), "{tag} {id}: {text}");
            for banned in ["carico", "carga", "load"] {
                assert!(!text.contains(banned), "{tag} {id}: {text}");
            }
        }
    }
}

#[test]
fn italian_contact_copy_names_depth_not_force() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let marks = catalog
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("profondità del contatto"), "{marks}");
    assert!(!marks.contains("intensità"), "{marks}");
    let flatten = catalog
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("distribuzione della profondità"), "{flatten}");
    assert!(!flatten.contains("forza"), "{flatten}");
}

#[test]
fn brazilian_contact_copy_names_depth_not_force() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    let marks = catalog
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("profundidade do contato"), "{marks}");
    assert!(!marks.contains("intensidade"), "{marks}");
    let flatten = catalog
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("distribuição da profundidade"), "{flatten}");
    assert!(!flatten.contains("força"), "{flatten}");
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
fn brazilian_layer_state_adjectives_agree_with_camada() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    let opaque = catalog
        .format("layer-opaque-again", Some(&args(&[("label", "L")])))
        .expect("message is present");
    let translucent = catalog
        .format("layer-translucent", Some(&args(&[("label", "L")])))
        .expect("message is present");
    assert!(opaque.starts_with("Opaca de novo"), "{opaque}");
    assert!(translucent.starts_with("Translúcida:"), "{translucent}");
    for text in [&opaque, &translucent] {
        assert!(!text.starts_with("Opaco"), "{text}");
        assert!(!text.starts_with("Translúcido"), "{text}");
    }
}

#[test]
fn brazilian_unmoved_export_says_not_moved() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    let fields = [("name", "S"), ("format", "F"), ("path", "P")];
    let plain = catalog
        .format("mesh-exported-unmoved", Some(&args(&fields)))
        .expect("message is present");
    let warnings = catalog
        .format(
            "mesh-exported-unmoved-warnings",
            Some(&args(&[
                ("name", "S"),
                ("format", "F"),
                ("warnings", "1"),
                ("path", "P"),
            ])),
        )
        .expect("message is present");
    for text in [plain, warnings] {
        assert!(text.contains("não movido"), "{text}");
        assert!(!text.contains("parado"), "{text}");
    }
}

#[test]
fn italian_gpu_retry_uses_second_person() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("gpu-retry-status")
        .expect("message is present");
    assert!(text.contains("salva il lavoro e riavvia OccluView"), "{text}");
    assert!(!text.contains("salvare"), "{text}");
    assert!(!text.contains("riavviare"), "{text}");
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
            assert!(text.to_lowercase().contains("wireframe"), "{tag} {id}: {text}");
            if id == "shell-preview-wireframe" {
                assert!(!text.to_lowercase().contains("reticolo"), "{tag} {id}: {text}");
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
fn italian_contact_details_hint_links_the_rule() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("contact-details-hint")
        .expect("message is present");
    assert!(text.contains("la regola di un colore per contatto"), "{text}");
    assert!(!text.contains("la regola un colore"), "{text}");
}

#[test]
fn brazilian_names_articulating_paper() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(text.contains("papel articular"), "{text}");
    assert!(!text.contains("papel de articular"), "{text}");
}

#[test]
fn brazilian_sculpt_kernel_pool_keeps_kernel() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .format("sculpt-failure-kernel-pool", Some(&args(&[("detail", "D")])))
        .expect("message is present");
    assert!(text.contains("kernels de escultura"), "{text}");
    assert!(!text.contains("núcleos"), "{text}");
}

#[test]
fn italian_and_brazilian_repair_toast_names_the_degenerate_face() {
    for (tag, one_expected, other_expected) in [
        ("it", "faccia degenere", "facce degeneri"),
        ("pt-BR", "face degenerada", "faces degeneradas"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let one = catalog
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 1)])))
            .expect("message is present");
        assert!(one.contains(one_expected), "{tag}: {one}");
        let other = catalog
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 3)])))
            .expect("message is present");
        assert!(other.contains(other_expected), "{tag}: {other}");
    }
}

#[test]
fn italian_scaled_scan_status_uses_italian_pose_word() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-status-scaled")
        .expect("message is present");
    assert!(text.contains("posa scalata"), "{text}");
    assert!(!text.contains("placement"), "{text}");
}

#[test]
fn italian_alignment_status_uses_adattamento_not_fit() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let refused = catalog
        .text("align-status-pose-refused")
        .expect("message is present");
    assert!(refused.contains("Adattamento finito"), "{refused}");
    let closed = catalog
        .text("align-session-closed-running")
        .expect("message is present");
    assert!(closed.contains("adattamento era in corso"), "{closed}");
    for text in [refused, closed] {
        let lower = text.to_lowercase();
        assert!(!mentions_word(&lower, "fit"), "{text}");
    }
}

#[test]
fn brazilian_through_selection_names_hidden_faces() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("meshedit-cell-through-hint")
        .expect("message is present");
    assert!(text.contains("faces ocultas"), "{text}");
    assert!(!text.contains("incluindo ocultos"), "{text}");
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
fn brazilian_export_failure_reports_files_not_written() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    for id in [
        "export-layers-saved-failed",
        "export-layers-saved-failed-renamed",
    ] {
        let one = strip_bidi_isolation(
            catalog
                .format(
                    id,
                    Some(&plural_args(
                        &[("dir", "D")],
                        &[("written", 1), ("failed", 1), ("renamed", 1)],
                    )),
                )
                .expect("message is present"),
        );
        assert!(one.contains("1 não foi gravado"), "{id}: {one}");
        let other = strip_bidi_isolation(
            catalog
                .format(
                    id,
                    Some(&plural_args(
                        &[("dir", "D")],
                        &[("written", 1), ("failed", 3), ("renamed", 1)],
                    )),
                )
                .expect("message is present"),
        );
        assert!(other.contains("3 não foram gravados"), "{id}: {other}");
        for text in [one, other] {
            assert!(!text.contains("não gravou"), "{id}: {text}");
            assert!(!text.contains("não gravaram"), "{id}: {text}");
        }
    }
}

#[test]
fn brazilian_exclusion_brush_hint_names_the_size() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("help-hint-align-measure-change-align-exclusion-brush-size")
        .expect("message is present");
    assert!(text.contains("Mudar o tamanho do pincel de exclusão"), "{text}");
}

#[test]
fn brazilian_object_select_copy_names_the_whole_object() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    for id in ["meshedit-status-hint-object", "sculpt-object-on"] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("selecioná-lo inteiro"), "{id}: {text}");
        assert!(!text.contains("para inteiro"), "{id}: {text}");
    }
}

#[test]
fn italian_contact_copy_uses_second_person_register() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    for (id, phrase) in [
        ("contact-close-hint", "Chiudi la lettura"),
        ("contact-flatten-hint", "Riduci ogni area"),
        (
            "help-hint-contacts-read-its-occlusal-contacts-against-the-scan-it-bites",
            "Leggi i contatti",
        ),
        (
            "help-hint-contacts-read-the-contact-depth-under-the-cursor",
            "Leggi la profondità",
        ),
        (
            "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
            "Sposta la profondità",
        ),
        (
            "help-hint-contacts-switch-between-marks-only-and-the-whole-approach",
            "Passa tra",
        ),
        (
            "help-hint-contacts-close-the-reading-and-take-the-marks-off-both-scans",
            "Chiudi la lettura",
        ),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(phrase), "{id}: {text}");
        for infinitive in ["Chiudere", "Ridurre", "Leggere", "Spostare", "Passare"] {
            assert!(!text.contains(infinitive), "{id}: {text}");
        }
    }
}

#[test]
fn italian_vertex_alpha_warning_agrees_with_alfa() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("mesh-warning-vertex-alpha")
        .expect("message is present");
    assert!(text.contains("stata scritta"), "{text}");
    assert!(!text.contains("stato scritto"), "{text}");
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
fn italian_mask_markings_use_one_term() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let fields = args(&[("name", "L")]);
    let fit = catalog
        .format("align-mask-fit-everywhere-report-one", Some(&fields))
        .expect("message is present");
    let invert = catalog
        .format("align-mask-invert-report-one", Some(&fields))
        .expect("message is present");
    assert!(fit.contains("marcature cancellate"), "{fit}");
    assert!(invert.contains("marcature invertite"), "{invert}");
    for text in [fit, invert] {
        assert!(!text.contains("contrassegni"), "{text}");
    }
}

#[test]
fn italian_mask_report_one_uses_the_matching_term() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let fields = args(&[("name", "L")]);
    for id in [
        "align-mask-fit-nowhere-report-one",
        "align-mask-automatic-report-one",
    ] {
        let text = catalog
            .format(id, Some(&fields))
            .expect("message is present");
        assert!(text.contains("matching"), "{id}: {text}");
        assert!(!text.contains("corrispondenza"), "{id}: {text}");
    }
}

#[test]
fn brazilian_measurement_tool_hint_names_the_tool() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("help-hint-align-measure-close-the-active-measurement-tool")
        .expect("message is present");
    assert!(text.contains("ferramenta de medição ativa"), "{text}");
    assert!(!text.contains("Fechar a medição ativa"), "{text}");
}

#[test]
fn brazilian_fixed_scan_label_agrees_with_escaneamento() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    assert_eq!(catalog.text("align-brush-fixed").as_deref(), Some("Fixo"));
    let status = catalog
        .text("align-fail-no-surface-fixed")
        .expect("message is present");
    assert!(status.contains("escaneamento fixo"), "{status}");
}

#[test]
fn brazilian_settings_changed_status_uses_the_localized_matching_term() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("align-status-settings-changed")
        .expect("message is present");
    assert!(text.contains("correspondência"), "{text}");
    assert!(!text.to_lowercase().contains("matching"), "{text}");
}

#[test]
fn italian_load_units_suggest_meters_agrees_with_dimensione() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("load-units-suggest-meters")
        .expect("message is present");
    assert!(text.contains("più piccola"), "{text}");
    assert!(!text.contains("più piccolo"), "{text}");
}

#[test]
fn italian_and_brazilian_markings_dropped_names_the_painting() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-markings-dropped")
        .expect("message is present");
    assert!(italian.contains("da quando sono state dipinte"), "{italian}");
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
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .format("select-splits", Some(&args(&fields)))
        .expect("message is present");
    assert!(italian.contains("in 261 parti"), "{italian}");
    assert!(!italian.contains("261 —"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .format("select-splits", Some(&args(&fields)))
        .expect("message is present");
    assert!(brazilian.contains("em 261 partes"), "{brazilian}");
    assert!(!brazilian.contains("261 —"), "{brazilian}");
}

#[test]
fn italian_hole_hint_is_a_complete_sentence() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("meshedit-cell-close-holes-hint")
        .expect("message is present");
    assert!(text.contains("Chiudi i buchi"), "{text}");
    assert!(
        text.contains("I bordi della scansione restano aperti."),
        "{text}"
    );
    assert!(!text.contains("Chiudi solo con"), "{text}");
}

#[test]
fn italian_object_select_copy_names_the_whole_object() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let status = catalog
        .text("meshedit-status-hint-object")
        .expect("message is present");
    assert!(status.contains("per selezionarlo tutto"), "{status}");
    assert!(!status.contains("per tutto"), "{status}");
    let sculpt = catalog
        .text("sculpt-object-on")
        .expect("message is present");
    assert!(sculpt.contains("selezionare tutto l’oggetto"), "{sculpt}");
    assert!(!sculpt.contains("per tutto"), "{sculpt}");
}

#[test]
fn italian_automatic_mask_report_uses_the_matching_term() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-mask-automatic-empty")
        .expect("message is present");
    assert!(text.starts_with("Matching ovunque"), "{text}");
    assert!(!text.contains("Corrispondenza"), "{text}");
}

#[test]
fn italian_and_brazilian_smooth_shortcut_uses_one_verb() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("sculpt-armed-smooth")
        .expect("message is present");
    assert!(italian.contains("Shift rafforza"), "{italian}");
    assert!(!italian.contains("Shift forza"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("sculpt-armed-smooth")
        .expect("message is present");
    assert!(brazilian.contains("Shift reforça"), "{brazilian}");
    assert!(!brazilian.contains("Shift força"), "{brazilian}");
}

#[test]
fn italian_fit_outdated_uses_the_matching_term() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("align-fit-outdated")
        .expect("message is present");
    assert!(text.contains("durante il matching"), "{text}");
    assert!(!text.contains("confronto"), "{text}");
}

#[test]
fn italian_and_brazilian_object_hint_names_a_multipart_stl() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("meshedit-cell-object-hint")
        .expect("message is present");
    assert!(italian.contains("STL composto da più parti"), "{italian}");
    assert!(!italian.contains("multiparti"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("meshedit-cell-object-hint")
        .expect("message is present");
    assert!(brazilian.contains("STL com várias partes"), "{brazilian}");
    assert!(!brazilian.contains("multipartes"), "{brazilian}");
}

#[test]
fn brazilian_stationary_hints_name_a_stationary_click() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    let menu = catalog
        .text("help-hint-navigation-open-the-layer-or-scene-menu-when-stationary")
        .expect("message is present");
    assert!(menu.contains("com clique parado"), "{menu}");
    let undo = catalog
        .text("help-hint-align-measure-undo-the-last-alignment-point-when-stationary")
        .expect("message is present");
    assert!(undo.contains("com clique parado"), "{undo}");
    assert!(!undo.contains("ponto parado"), "{undo}");
    let clear = catalog
        .text("help-hint-align-measure-clear-measurements-when-stationary")
        .expect("message is present");
    assert!(clear.contains("com clique parado"), "{clear}");
    assert!(!clear.contains("medições parado"), "{clear}");
}

#[test]
fn brazilian_select_faces_first_uses_an_adverb() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("edit-select-faces-first")
        .expect("message is present");
    assert!(text.contains("primeiro"), "{text}");
    assert!(!text.contains(" antes"), "{text}");
}

#[test]
fn brazilian_gpu_failure_reports_a_problem_while_drawing() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("gpu-failed-summary")
        .expect("message is present");
    assert!(
        text.contains("reportou um problema ao desenhar"),
        "{text}"
    );
    assert!(!text.contains("falhou ao desenhar"), "{text}");
}

#[test]
fn brazilian_closed_running_alignment_says_the_fit_was_discarded() {
    let text = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("align-session-closed-running")
        .expect("message is present");
    assert!(text.contains("estava em andamento"), "{text}");
    assert!(text.contains("foi descartado"), "{text}");
    assert!(
        text.contains("exatamente como você viu por último"),
        "{text}"
    );
    assert!(!text.contains("foi solto"), "{text}");
    assert!(!text.contains("rodava"), "{text}");
}

#[test]
fn italian_bridge_gap_error_uses_preserved() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("bridge-err-gap")
        .expect("message is present");
    assert!(text.contains("gap non conservato"), "{text}");
    assert!(!text.contains("gap non tenuto"), "{text}");
}

#[test]
fn italian_export_copy_uses_esportazione() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let title = catalog
        .text("mesh-export-failed-title")
        .expect("message is present");
    assert!(title.contains("Esportazione livello fallita"), "{title}");
    assert!(!title.contains("Export livello"), "{title}");
    let summary = catalog
        .format("mesh-export-failed-summary", Some(&args(&[("detail", "D")])))
        .expect("message is present");
    assert!(
        summary.contains("Esportazione livello fallita"),
        "{summary}"
    );
    assert!(!summary.contains("Export livello"), "{summary}");
    let remember = catalog
        .text("settings-remember-export")
        .expect("message is present");
    assert!(remember.contains("cartella di esportazione"), "{remember}");
    assert!(!remember.contains("cartella di export"), "{remember}");
}

#[test]
fn italian_and_brazilian_bridge_needs_a_triangle_mesh() {
    let italian = Catalog::build("it")
        .expect("it catalog builds")
        .text("bridge-needs-mesh")
        .expect("message is present");
    assert!(italian.contains("mesh di triangoli visibile"), "{italian}");
    let brazilian = Catalog::build("pt-BR")
        .expect("pt-BR catalog builds")
        .text("bridge-needs-mesh")
        .expect("message is present");
    assert!(
        brazilian.contains("malha de triângulos visível"),
        "{brazilian}"
    );
}

#[test]
fn italian_and_brazilian_locked_status_names_the_snapshot_limit() {
    for (tag, limit) in [
        ("it", "snapshot troppo grande"),
        ("pt-BR", "snapshot grande demais"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let edit = catalog
            .format("edit-locked-status", Some(&args(&[("status", "S")])))
            .expect("message is present");
        let sculpt = catalog
            .text("sculpt-applied-locked")
            .expect("message is present");
        let bridge = catalog
            .text("bridge-complete-locked")
            .expect("message is present");
        for text in [edit, sculpt, bridge] {
            assert!(text.contains(limit), "{tag}: {text}");
            assert!(!text.contains("snapshot enorme"), "{tag}: {text}");
        }
    }
}

#[test]
fn italian_and_brazilian_arrow_removed_keeps_one_arrow_removed() {
    for (tag, two_expected, one_expected) in [
        (
            "it",
            "Freccia rimossa — restano 2 coppie",
            "Freccia rimossa — resta 1 coppia",
        ),
        (
            "pt-BR",
            "Seta removida — restam 2 pares",
            "Seta removida — resta 1 par",
        ),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let two = strip_bidi_isolation(
            catalog
                .format("align-arrow-removed", Some(&plural_args(&[], &[("n", 2)])))
                .expect("message is present"),
        );
        assert_eq!(two, two_expected, "{tag}");
        let one = strip_bidi_isolation(
            catalog
                .format("align-arrow-removed", Some(&plural_args(&[], &[("n", 1)])))
                .expect("message is present"),
        );
        assert_eq!(one, one_expected, "{tag}");
    }
}

#[test]
fn italian_history_messages_use_cronologia() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    let finishing = catalog
        .text("sculpt-finishing-history")
        .expect("message is present");
    assert!(finishing.contains("modifica alla cronologia"), "{finishing}");
    assert!(!finishing.contains("storia"), "{finishing}");
    let stepped = catalog
        .text("align-status-stepped")
        .expect("message is present");
    assert!(stepped.contains("Passo nella cronologia"), "{stepped}");
    assert!(!stepped.contains("storia"), "{stepped}");
}

#[test]
fn brazilian_history_messages_are_complete() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    let finishing = catalog
        .text("sculpt-finishing-history")
        .expect("message is present");
    assert!(finishing.contains("antes da alteração no histórico"), "{finishing}");
    assert!(!finishing.contains("antes do histórico"), "{finishing}");
    let stepped = catalog
        .text("align-status-stepped")
        .expect("message is present");
    assert_eq!(stepped, "Passou pelo histórico");
}

#[test]
fn brazilian_bridge_split_uses_ponte() {
    let catalog = Catalog::build("pt-BR").expect("pt-BR catalog builds");
    for id in [
        "layer-menu-split-bridge",
        "bridge-panel-title",
        "bridge-apply",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("Dividir ponte"), "{id}: {text}");
        assert!(!text.contains("bridge"), "{id}: {text}");
    }
    let miss = catalog
        .text("bridge-err-miss")
        .expect("message is present");
    assert!(miss.contains("a ponte"), "{miss}");
    assert!(!miss.contains("bridge"), "{miss}");
}
