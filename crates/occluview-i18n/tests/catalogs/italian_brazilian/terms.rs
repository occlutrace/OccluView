//! Italian and Brazilian terminology, history and status copy checks.

use occluview_i18n::{Catalog, args, plural_args};

use crate::strip_bidi_isolation;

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
    assert!(text.contains("reportou um problema ao desenhar"), "{text}");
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
        .format(
            "mesh-export-failed-summary",
            Some(&args(&[("detail", "D")])),
        )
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
    assert!(
        finishing.contains("modifica alla cronologia"),
        "{finishing}"
    );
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
    assert!(
        finishing.contains("antes da alteração no histórico"),
        "{finishing}"
    );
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
    let miss = catalog.text("bridge-err-miss").expect("message is present");
    assert!(miss.contains("a ponte"), "{miss}");
    assert!(!miss.contains("bridge"), "{miss}");
}
