use super::*;

#[test]
fn export_status_can_carry_writer_warnings_without_dropping_the_success() {
    let locale = crate::i18n::LocaleManager::for_tests();
    let rendered =
        append_mesh_export_warnings("Scene saved".to_owned(), Some("UVs not included"), &locale);

    assert!(rendered.starts_with("Scene saved"));
    assert!(rendered.contains("UVs not included"));
}
