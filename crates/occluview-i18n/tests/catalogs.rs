#![expect(
    clippy::expect_used,
    reason = "test lookups panic when an embedded catalog or message is missing"
)]

//! Copy checks for the embedded Fluent catalogs.
//!
//! These tests pin the wording that a key-parity check does not cover: terminology,
//! grammatical agreement, second-person register, keyboard and mouse names,
//! decimal separators, and typographic apostrophes. Expected phrases are
//! literals from the `.ftl` files. Change a message and its test together.
//! `en.ftl` is canonical, and the app build script rejects a catalog whose keys
//! differ from English.

use occluview_i18n::{Catalog, args, embedded_source, plural_args};

fn german_catalog() -> Catalog {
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
fn english_ui_scale_uses_a_decimal_point() {
    let text = Catalog::build("en")
        .expect("en catalog builds")
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("1.0"), "{text}");
    assert!(!text.contains("1,0"), "{text}");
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
        assert!(
            text.contains("Ebene") || text.contains("Ebenen"),
            "{id}: {text}"
        );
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
fn contact_copy_describes_depth_not_force() {
    let english = Catalog::build("en").expect("en catalog builds");
    let german = german_catalog();

    let marks = english
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("contact depth"), "{marks}");
    assert!(!marks.contains("how hard"), "{marks}");

    let flatten = english
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("depth distribution"), "{flatten}");
    assert!(!flatten.contains("force"), "{flatten}");

    let marks = german
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("Kontakttiefe"), "{marks}");
    assert!(!marks.contains("Stärke"), "{marks}");

    let flatten = german
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("Tiefenverteilung"), "{flatten}");
    assert!(!flatten.contains("Kraft"), "{flatten}");
}

#[test]
fn spanish_navigation_hints_use_one_mouse_button_vocabulary() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    for id in [
        "help-hintline-navigation",
        "help-hintline-navigation-macos-pan",
        "help-hintline-navigation-macos-zoom",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains("BCM"), "{id}: {text}");
        assert!(!text.contains("MMB"), "{id}: {text}");
    }
}

#[test]
fn spanish_names_the_wireframe_consistently() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    for id in [
        "layer-menu-hide-wireframe",
        "layer-menu-show-wireframe",
        "help-hint-layers-preview-toggle-preview-wireframe",
        "shell-preview-wireframe",
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.to_lowercase().contains("malla de alambre"), "{id}: {text}");
    }
}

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
    for line in source.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        assert!(!line.contains('\''), "{line}");
    }
}

#[test]
fn catalogs_translate_the_off_state() {
    for (tag, translated) in [("es", "desactivad"), ("fr", "désactiv")] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in [
            "meshedit-limit-drag-hint",
            "sculpt-off",
            "sculpt-object-off",
        ] {
            let text = catalog.text(id).expect("message is present");
            assert!(!text.contains("Off"), "{tag} {id}: {text}");
            assert!(!text.contains(" off"), "{tag} {id}: {text}");
            assert!(
                text.to_lowercase().contains(translated),
                "{tag} {id}: {text}"
            );
        }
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
            assert!(
                text.split_whitespace().all(|word| word != "Sculpt"),
                "{tag} {id}: {text}"
            );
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
fn spanish_imperative_copy_uses_tu() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    for (id, tu, usted) in [
        ("cut-blocked-by-edit", "Termina la edición", "Termine la edición"),
        ("sculpt-input-overflow", "Repite el trazo.", "Repita el trazo."),
        (
            "gpu-retry-status",
            "guarda tu trabajo y reinicia OccluView",
            "guarde su trabajo y reinicie OccluView",
        ),
        ("contact-antagonist-pick-hint", "Elige otra capa", "Elija otra capa"),
        (
            "contact-status-needs-second-hint",
            "Abre el escaneo antagonista o muéstralo de nuevo y empieza la lectura",
            "Abra el escaneo antagonista o muéstrelo de nuevo y empiece la lectura",
        ),
        (
            "contact-status-subject-unusable-hint",
            "Muéstralo de nuevo o déjalo",
            "Muéstrelo de nuevo o déjelo",
        ),
        (
            "contact-status-antagonist-unusable-hint",
            "Muéstralo de nuevo o déjalo",
            "Muéstrelo de nuevo o déjelo",
        ),
        (
            "contact-status-no-overlap-hint",
            "Comprueba que estén en oclusión",
            "Compruebe que estén en oclusión",
        ),
        ("contact-status-failed-hint", "Lee de nuevo", "Lea de nuevo"),
        ("help-hintline-contacts", "mueve «rojo en»", "mueva «rojo en»"),
        ("layer-menu-contacts-unavailable", "muestra o abre antes", "muestre o abra antes"),
        ("load-units-unclear", "compruébalo", "compruébelo"),
        ("load-superseded-parked-open", "responde primero", "responda primero"),
        ("workspace-wait-edit", "Primero termina o cancela", "Primero termine o cancele"),
        ("workspace-wait-load", "Espera a que terminen", "Espere a que terminen"),
        ("workspace-wait-gesture", "Primero termina el gesto", "Primero termine el gesto"),
        ("workspace-history-order", "Primero deshaz los cambios", "Primero deshaga los cambios"),
        ("workspace-close-dialog", "Primero cierra el diálogo", "Primero cierre el diálogo"),
        ("measure-units-unverified", "revisa la capa marcada", "revise la capa marcada"),
        ("load-units-multiple", "Revisa el menú", "Revise el menú"),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(tu), "{id}: {text}");
        assert!(!text.contains(usted), "{id}: {text}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_name_the_refine_control() {
    for (tag, refined) in [("it", "Matching preciso pronto"), ("pt-BR", "Ajuste fino pronto")] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in [
            "align-map-requires-refine",
            "align-status-measure-unavailable",
            "align-status-aligned",
            "align-status-refined",
        ] {
            let text = catalog.text(id).expect("message is present");
            assert!(!text.contains("Best fit"), "{tag} {id}: {text}");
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
            for token in lower.split(|c: char| !c.is_alphabetic()) {
                assert!(token != "scan" && token != "scans", "{tag} {id}: {text}");
            }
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
    for line in source.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        assert!(!line.contains('\''), "{line}");
    }
}

#[test]
fn italian_and_brazilian_catalogs_translate_the_off_state() {
    for (tag, translated) in [("it", "disattivat"), ("pt-BR", "desativad")] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        for id in [
            "meshedit-limit-drag-hint",
            "sculpt-off",
            "sculpt-object-off",
        ] {
            let text = catalog.text(id).expect("message is present");
            let lower = text.to_lowercase();
            for token in lower.split(|c: char| !c.is_alphabetic()) {
                assert!(token != "off", "{tag} {id}: {text}");
            }
            assert!(lower.contains(translated), "{tag} {id}: {text}");
        }
    }
}

#[test]
fn russian_layer_units_confirmation_translates_undo() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("layer-units-confirmed")
        .expect("renders");
    assert!(text.contains("Отмена возвращает"), "{text}");
    assert!(!text.contains("Undo"), "{text}");
}

#[test]
fn russian_bridge_side_failure_is_grammatical() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .format(
            "bridge-err-invalid-side",
            Some(&args(&[("side", "Part A")])),
        )
        .expect("renders");
    assert!(text.contains("проверка для"), "{text}");
    assert!(text.contains("Part A"), "{text}");
    assert!(text.contains("не прошла"), "{text}");
}

#[test]
fn russian_bridge_copy_uses_setka_for_mesh() {
    let source = embedded_source("ru").expect("ru catalog is embedded");
    assert!(!source.contains("меш"));
    let catalog = Catalog::build("ru").expect("ru catalog builds");
    let no_result = catalog
        .text("bridge-err-no-result")
        .expect("message is present");
    assert!(no_result.contains("Исходная сетка сохранена"), "{no_result}");
    let needs_mesh = catalog
        .text("bridge-needs-mesh")
        .expect("message is present");
    assert!(needs_mesh.contains("видимая треугольная сетка"), "{needs_mesh}");
    let changed = catalog
        .text("bridge-canceled-changed")
        .expect("message is present");
    assert!(changed.contains("исходная сетка изменилась"), "{changed}");
}

#[test]
fn russian_sculpt_failure_names_the_localized_tool() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("sculpt-failure-worker-state-poisoned")
        .expect("renders");
    assert!(text.contains("перезапустите скульптинг"), "{text}");
    assert!(!text.contains("Sculpt"), "{text}");
}

#[test]
fn russian_smooth_shortcut_uses_one_verb() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("sculpt-armed-smooth")
        .expect("renders");
    assert!(text.contains("Shift усиливает сглаживание"), "{text}");
    assert!(!text.contains("форсирует"), "{text}");
}

#[test]
fn russian_selection_split_count_is_grammatical() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .format(
            "select-splits",
            Some(&args(&[("parts", "261"), ("layer", "L")])),
        )
        .expect("renders");
    assert!(text.contains("несколько частей"), "{text}");
    assert!(text.contains("261"), "{text}");
}

#[test]
fn russian_contact_copy_names_depth_not_load_or_force() {
    let catalog = Catalog::build("ru").expect("ru catalog builds");

    let marks = catalog
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("глубине контакта"), "{marks}");
    assert!(!marks.contains("силе"), "{marks}");

    let flatten = catalog
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("распределение глубины"), "{flatten}");
    assert!(!flatten.contains("силы"), "{flatten}");

    let approach = catalog
        .text("contact-mode-approach-hint")
        .expect("message is present");
    assert!(approach.contains("глубину контакта"), "{approach}");
    assert!(!approach.contains("нагруз"), "{approach}");

    assert_eq!(
        catalog.text("contact-load-label").as_deref(),
        Some("красный при")
    );

    let load_hint = catalog
        .text("contact-load-hint")
        .expect("message is present");
    assert!(load_hint.contains("достигает красного"), "{load_hint}");
    assert!(!load_hint.contains("нагруз"), "{load_hint}");

    assert_eq!(
        catalog.text("contact-readout-load").as_deref(),
        Some("глубина")
    );

    let hintline = catalog
        .text("help-hintline-contacts")
        .expect("message is present");
    assert!(hintline.contains("«красный при»"), "{hintline}");
    assert!(!hintline.contains("нагруз"), "{hintline}");

    let move_hint = catalog
        .text("help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded")
        .expect("message is present");
    assert!(move_hint.contains("достигает красного"), "{move_hint}");
    assert!(!move_hint.contains("нагруз"), "{move_hint}");
}

#[test]
fn russian_ui_scale_uses_a_decimal_comma() {
    let text = Catalog::build("ru")
        .expect("ru catalog builds")
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("1,0"), "{text}");
    assert!(!text.contains("1.0"), "{text}");
}

#[test]
fn russian_ui_scale_hint_names_the_system_scale() {
    let text = Catalog::build("ru")
        .expect("ru catalog builds")
        .text("settings-scale-hint")
        .expect("message is present");
    assert!(text.contains("системный масштаб"), "{text}");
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
        german_catalog()
            .text("align-status-refined")
            .as_deref(),
        Some("Best-Fit-Matching bereit")
    );
}

#[test]
fn german_skipped_rim_reason_uses_the_topology_term() {
    assert_eq!(
        german_catalog()
            .text("repair-copy-skipped-rims")
            .as_deref(),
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
        "Nur Oberfläche unterhalb dieser Distanz beeinflusst das Matching. Ein großer Wert kann das Ergebnis verschlechtern."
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
fn english_orientation_labels_name_surface_orientation() {
    let catalog = Catalog::build("en").expect("en catalog builds");
    for (id, expected) in [
        ("align-orientation-title", "Surface orientation must match"),
        ("align-orientation-match", "Surface orientation must match"),
        ("align-orientation-inverted", "Surface orientation must match when inverted"),
        ("align-orientation-ignored", "Surface orientation is ignored"),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert_eq!(text, expected, "{id}");
        assert!(!text.contains("Surfaces orientation"), "{id}: {text}");
        assert!(!text.contains("shall"), "{id}: {text}");
    }
}

#[test]
fn spanish_contact_copy_names_depth_not_intensity() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    let marks = catalog
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(marks.contains("profundidad de contacto"), "{marks}");
    assert!(!marks.contains("intensidad"), "{marks}");
    let flatten = catalog
        .text("contact-flatten-hint")
        .expect("message is present");
    assert!(flatten.contains("distribución de profundidad"), "{flatten}");
    assert!(!flatten.contains("fuerza"), "{flatten}");
}

#[test]
fn spanish_contact_ramp_copy_names_red_not_load() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    for id in [
        "contact-load-label",
        "contact-load-hint",
        "help-hintline-contacts",
        "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
    ] {
        let text = catalog.text(id).expect("message is present").to_lowercase();
        assert!(text.contains("rojo"), "{id}: {text}");
        assert!(!text.contains("carga"), "{id}: {text}");
    }
    let approach = catalog
        .text("contact-mode-approach-hint")
        .expect("message is present")
        .to_lowercase();
    assert!(approach.contains("profundidad de contacto"), "{approach}");
    assert!(!approach.contains("carga"), "{approach}");
    assert_eq!(
        catalog.text("contact-readout-load").as_deref(),
        Some("profundidad")
    );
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
fn spanish_layer_state_adjectives_agree_with_capa() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    let label = [("label", "L")];
    let opaque = catalog
        .format("layer-opaque-again", Some(&args(&label)))
        .expect("message is present");
    assert!(opaque.starts_with("Opaca de nuevo"), "{opaque}");
    let translucent = catalog
        .format("layer-translucent", Some(&args(&label)))
        .expect("message is present");
    assert!(translucent.starts_with("Translúcida:"), "{translucent}");
    for text in [&opaque, &translucent] {
        for wrong in ["Opaco", "Translúcido"] {
            assert!(!text.starts_with(wrong), "{text}");
        }
    }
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
fn french_contact_balance_area_agrees_with_surface() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("contact-stats-balance-hover")
        .expect("message is present");
    assert!(text.contains("Surface de contact divisée"), "{text}");
    assert!(!text.contains("Aire de contact divisé"), "{text}");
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
fn english_and_german_contact_copy_avoid_physical_load_terms() {
    for (tag, label, readout, hint_fragment) in [
        ("en", "red at", "depth", "reaches red"),
        ("de", "rot bei", "Tiefe", "Rot erreicht"),
    ] {
        let catalog = Catalog::build(tag).expect("catalog builds");
        let load_label = catalog
            .text("contact-load-label")
            .expect("message is present");
        assert_eq!(load_label, label, "{tag}");
        let load_readout = catalog
            .text("contact-readout-load")
            .expect("message is present");
        assert_eq!(load_readout, readout, "{tag}");
        let load_hint = catalog
            .text("contact-load-hint")
            .expect("message is present");
        assert!(load_hint.contains(hint_fragment), "{tag}: {load_hint}");
        for id in [
            "contact-mode-approach-hint",
            "contact-load-hint",
            "help-hintline-contacts",
            "help-hint-contacts-move-the-depth-the-ramp-calls-fully-loaded",
        ] {
            let text = catalog
                .text(id)
                .expect("message is present")
                .to_lowercase();
            for banned in ["load", "heavy", "belast"] {
                assert!(!text.contains(banned), "{tag} {id}: {text}");
            }
        }
    }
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
fn cut_hints_name_the_mesh_editing_and_cut_view_labels() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let blocked = spanish
        .text("cut-blocked-by-edit")
        .expect("message is present");
    assert!(blocked.contains("edición de mallas"), "{blocked}");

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

/// Remove the bidi isolation marks Fluent inserts around placeables.
fn strip_bidi_isolation(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn repair_toast_names_the_degenerate_face() {
    let spanish = Catalog::build("es").expect("es catalog builds");
    let one = strip_bidi_isolation(
        spanish
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 1)])))
            .expect("message is present"),
    );
    assert!(one.contains("eliminada 1 cara degenerada"), "{one}");
    let other = strip_bidi_isolation(
        spanish
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 3)])))
            .expect("message is present"),
    );
    assert!(other.contains("eliminadas 3 caras degeneradas"), "{other}");

    let french = Catalog::build("fr").expect("fr catalog builds");
    let one = strip_bidi_isolation(
        french
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 1)])))
            .expect("message is present"),
    );
    assert!(one.contains("supprimée 1 face dégénérée"), "{one}");
    let other = strip_bidi_isolation(
        french
            .format("repair-toast-slivers", Some(&plural_args(&[], &[("count", 3)])))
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
        assert!(text.contains("instantánea demasiado grande"), "{id}: {text}");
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
fn spanish_align_brush_inverse_uses_the_erase_verb() {
    let text = Catalog::build("es")
        .expect("es catalog builds")
        .text("align-brush-inverse-hint")
        .expect("message is present");
    assert!(text.contains("Arrastrar borra en vez de marcar"), "{text}");
    assert!(!text.contains("pela"), "{text}");
}

#[test]
fn spanish_names_articulating_paper() {
    let text = Catalog::build("es")
        .expect("es catalog builds")
        .text("contact-mode-marks-hint")
        .expect("message is present");
    assert!(text.contains("papel de articulación"), "{text}");
    assert!(!text.contains("papel de articular"), "{text}");
}

#[test]
fn spanish_inconsistent_arrows_hint_names_each_arrow() {
    let text = Catalog::build("es")
        .expect("es catalog builds")
        .text("align-reject-inconsistent")
        .expect("message is present");
    assert!(text.contains("cada flecha una el mismo punto"), "{text}");
    assert!(!text.contains("cada una una"), "{text}");
}

#[test]
fn spanish_smooth_shortcut_uses_the_strengthen_verb() {
    let text = Catalog::build("es")
        .expect("es catalog builds")
        .text("sculpt-armed-smooth")
        .expect("message is present");
    assert!(text.contains("Shift refuerza"), "{text}");
    assert!(!text.contains("Shift fuerza"), "{text}");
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
    assert!(text.contains("Les bords du scan restent ouverts."), "{text}");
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
    assert!(text.contains("la règle d’une couleur par contact"), "{text}");
    assert!(!text.contains("la règle une couleur"), "{text}");
}

#[test]
fn french_unsaved_hint_does_not_say_cancel_cancels() {
    let text = Catalog::build("fr")
        .expect("fr catalog builds")
        .text("meshedit-status-unsaved-hint")
        .expect("message is present");
    assert!(text.contains("Annuler abandonne les modifications"), "{text}");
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
        for token in lower.split(|c: char| !c.is_alphabetic()) {
            assert!(token != "fit", "{text}");
        }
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
fn russian_too_large_message_avoids_plural_pronoun_for_one_gib() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .format(
            "load-file-too-large",
            Some(&args(&[("size", "2,5"), ("limit", "1")])),
        )
        .expect("renders");
    assert!(
        text.contains("больше, чем программа читает за один раз"),
        "{text}"
    );
    assert!(!text.contains("которые программа"), "{text}");
}

#[test]
fn russian_renamed_file_count_agrees_with_verb() {
    let catalog = Catalog::build("ru").expect("ru builds");
    let renamed = catalog
        .format(
            "export-layers-saved-renamed",
            Some(&plural_args(&[("dir", "D")], &[("written", 1), ("renamed", 2)])),
        )
        .expect("renders");
    assert!(renamed.contains("файла переименованы"), "{renamed}");
    assert!(!renamed.contains("переименовано"), "{renamed}");
    let failed = catalog
        .format(
            "export-layers-saved-failed-renamed",
            Some(&plural_args(
                &[("dir", "D")],
                &[("written", 1), ("failed", 1), ("renamed", 2)],
            )),
        )
        .expect("renders");
    assert!(failed.contains("файла переименованы"), "{failed}");
    assert!(!failed.contains("переименовано"), "{failed}");
}

#[test]
fn russian_inverted_orientation_label_names_inversion() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("align-orientation-inverted")
        .expect("renders");
    assert!(text.contains("при инверсии"), "{text}");
    assert!(!text.contains("инверсно"), "{text}");
}

#[test]
fn russian_align_worker_status_uses_vorker() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("align-status-worker-unavailable")
        .expect("renders");
    assert!(text.contains("Воркер совмещения"), "{text}");
    assert!(!text.contains("Обработчик совмещения"), "{text}");
}

#[test]
fn russian_lasso_hint_names_the_start_point() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("sculpt-lasso-armed")
        .expect("renders");
    assert!(text.contains("клик по начальной точке"), "{text}");
    assert!(!text.contains("в начало"), "{text}");
}
