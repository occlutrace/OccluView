//! Spanish catalog checks.

use occluview_i18n::{Catalog, args};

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
        assert!(
            text.to_lowercase().contains("malla de alambre"),
            "{id}: {text}"
        );
    }
}

fn assert_edit_and_contact_imperatives_use_tu(catalog: &Catalog) {
    for (id, tu, usted) in [
        (
            "cut-blocked-by-edit",
            "Termina la edición",
            "Termine la edición",
        ),
        (
            "sculpt-input-overflow",
            "Repite el trazo.",
            "Repita el trazo.",
        ),
        (
            "gpu-retry-status",
            "guarda tu trabajo y reinicia OccluView",
            "guarde su trabajo y reinicie OccluView",
        ),
        (
            "contact-antagonist-pick-hint",
            "Elige otra capa",
            "Elija otra capa",
        ),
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
        (
            "help-hintline-contacts",
            "mueve «rojo en»",
            "mueva «rojo en»",
        ),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(tu), "{id}: {text}");
        assert!(!text.contains(usted), "{id}: {text}");
    }
}

fn assert_workspace_and_load_imperatives_use_tu(catalog: &Catalog) {
    for (id, tu, usted) in [
        (
            "layer-menu-contacts-unavailable",
            "muestra o abre antes",
            "muestre o abra antes",
        ),
        ("load-units-unclear", "compruébalo", "compruébelo"),
        (
            "load-superseded-parked-open",
            "responde primero",
            "responda primero",
        ),
        (
            "workspace-wait-edit",
            "Primero termina o cancela",
            "Primero termine o cancele",
        ),
        (
            "workspace-wait-load",
            "Espera a que terminen",
            "Espere a que terminen",
        ),
        (
            "workspace-wait-gesture",
            "Primero termina el gesto",
            "Primero termine el gesto",
        ),
        (
            "workspace-history-order",
            "Primero deshaz los cambios",
            "Primero deshaga los cambios",
        ),
        (
            "workspace-close-dialog",
            "Primero cierra el diálogo",
            "Primero cierre el diálogo",
        ),
        (
            "measure-units-unverified",
            "revisa la capa marcada",
            "revise la capa marcada",
        ),
        ("load-units-multiple", "Revisa el menú", "Revise el menú"),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(tu), "{id}: {text}");
        assert!(!text.contains(usted), "{id}: {text}");
    }
}

#[test]
fn spanish_imperative_copy_uses_tu() {
    let catalog = Catalog::build("es").expect("es catalog builds");
    assert_edit_and_contact_imperatives_use_tu(&catalog);
    assert_workspace_and_load_imperatives_use_tu(&catalog);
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
fn spanish_orientation_either_hint_names_directions() {
    let text = Catalog::build("es")
        .expect("es catalog builds")
        .format("align-orientation-either-hint", None)
        .expect("message is present");
    assert!(text.contains("Acepta ambos sentidos."), "{text}");
    assert!(!text.contains("ambas caras"), "{text}");
}
