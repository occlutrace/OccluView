//! Italian catalog checks.

use occluview_i18n::{Catalog, args, embedded_source};

use super::assert_no_ascii_apostrophes;
use super::mentions_word;

#[test]
fn italian_interactive_copy_uses_one_second_person_register() {
    let catalog = Catalog::build("it").expect("it catalog builds");
    for (id, phrase) in [
        (
            "help-hint-align-measure-end-a-ruler-on-a-ruler-line",
            "termina il righello",
        ),
        (
            "help-hint-align-measure-switch-between-any-angle-and-90",
            "Passa da angolo libero",
        ),
        (
            "contact-status-needs-second-hint",
            "Apri la scansione antagonista",
        ),
        (
            "contact-status-no-overlap-hint",
            "Verifica che siano in occlusione",
        ),
        ("load-units-unclear", "verifica con una misura nota"),
        (
            "load-superseded-parked-open",
            "rispondi prima al suo avviso",
        ),
    ] {
        let text = catalog.text(id).expect("message is present");
        assert!(text.contains(phrase), "{id}: {text}");
        for wrong in [
            "terminare",
            "Passare",
            "Aprite",
            "Verificate",
            "verifichi",
            "risponda",
        ] {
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
fn italian_messages_use_typographic_apostrophes() {
    let source = embedded_source("it").expect("it catalog is embedded");
    assert_no_ascii_apostrophes(source);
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
    assert!(
        flatten.contains("distribuzione della profondità"),
        "{flatten}"
    );
    assert!(!flatten.contains("forza"), "{flatten}");
}

#[test]
fn italian_gpu_retry_uses_second_person() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("gpu-retry-status")
        .expect("message is present");
    assert!(
        text.contains("salva il lavoro e riavvia OccluView"),
        "{text}"
    );
    assert!(!text.contains("salvare"), "{text}");
    assert!(!text.contains("riavviare"), "{text}");
}

#[test]
fn italian_contact_details_hint_links_the_rule() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("contact-details-hint")
        .expect("message is present");
    assert!(
        text.contains("la regola di un colore per contatto"),
        "{text}"
    );
    assert!(!text.contains("la regola un colore"), "{text}");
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
fn italian_load_units_suggest_meters_agrees_with_dimensione() {
    let text = Catalog::build("it")
        .expect("it catalog builds")
        .text("load-units-suggest-meters")
        .expect("message is present");
    assert!(text.contains("più piccola"), "{text}");
    assert!(!text.contains("più piccolo"), "{text}");
}
