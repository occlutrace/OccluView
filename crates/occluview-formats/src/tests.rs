use super::V1_OPEN_EXTENSIONS;

#[test]
fn v1_open_extensions_match_product_contract() {
    for extension in V1_OPEN_EXTENSIONS {
        assert!(
            crate::probe::by_extension(extension).is_some(),
            "{extension}"
        );
    }
    let mut unique = V1_OPEN_EXTENSIONS.to_vec();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        V1_OPEN_EXTENSIONS.len(),
        "duplicate extension"
    );
}
