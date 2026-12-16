//! Russian catalog checks.

use occluview_i18n::{Catalog, args, embedded_source, plural_args};

use super::strip_bidi_isolation;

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
    assert!(
        no_result.contains("Исходная сетка сохранена"),
        "{no_result}"
    );
    let needs_mesh = catalog
        .text("bridge-needs-mesh")
        .expect("message is present");
    assert!(
        needs_mesh.contains("видимая треугольная сетка"),
        "{needs_mesh}"
    );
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
            Some(&plural_args(
                &[("dir", "D")],
                &[("written", 1), ("renamed", 2)],
            )),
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

#[test]
fn russian_bridge_disc_limit_is_a_complete_sentence() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .format(
            "bridge-err-limit",
            Some(&args(&[("need", "2"), ("max", "1")])),
        )
        .expect("renders");
    assert!(text.contains("что выше безопасного лимита"), "{text}");
    let text = strip_bidi_isolation(text);
    assert!(text.contains("диск 2 мм"), "{text}");
    assert!(text.contains("лимита 1 мм"), "{text}");
}

#[test]
fn russian_automatic_mask_report_names_matching() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("align-mask-automatic-empty")
        .expect("renders");
    assert!(text.contains("Совмещение по всей поверхности"), "{text}");
    assert!(!text.contains("Совпадение"), "{text}");
}

#[test]
fn russian_help_basic_rows_name_the_visible_controls() {
    let catalog = Catalog::build("ru").expect("ru builds");
    assert_eq!(
        catalog.text("help-basic-tools").as_deref(),
        Some("Правка / Сопоставление / Сечение")
    );
    assert_eq!(
        catalog.text("help-basic-sculpt").as_deref(),
        Some("Добавить/Удалить / Сгладить")
    );
}

#[test]
fn russian_closed_running_session_keeps_scans_as_seen() {
    let text = Catalog::build("ru")
        .expect("ru builds")
        .text("align-session-closed-running")
        .expect("renders");
    assert!(
        text.contains("сканы остались точно такими, какими вы их видели"),
        "{text}"
    );
    assert!(!text.contains("сканы как вы их видели"), "{text}");
}

#[test]
fn russian_brush_role_labels_agree_with_scan_gender() {
    let catalog = Catalog::build("ru").expect("ru catalog builds");
    assert_eq!(
        catalog.text("align-brush-moving").as_deref(),
        Some("Подвижный")
    );
    assert_eq!(
        catalog.text("align-brush-fixed").as_deref(),
        Some("Неподвижный")
    );
    assert_eq!(catalog.text("align-brush-both").as_deref(), Some("Оба"));
}
