//! Brazilian Portuguese catalog checks.

use occluview_i18n::{Catalog, args, plural_args};

use super::strip_bidi_isolation;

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
    assert!(
        flatten.contains("distribuição da profundidade"),
        "{flatten}"
    );
    assert!(!flatten.contains("força"), "{flatten}");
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
        .format(
            "sculpt-failure-kernel-pool",
            Some(&args(&[("detail", "D")])),
        )
        .expect("message is present");
    assert!(text.contains("kernels de escultura"), "{text}");
    assert!(!text.contains("núcleos"), "{text}");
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
    assert!(
        text.contains("Mudar o tamanho do pincel de exclusão"),
        "{text}"
    );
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
