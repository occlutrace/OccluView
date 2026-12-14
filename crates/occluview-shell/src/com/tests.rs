use super::com_entry;

#[test]
fn com_entry_returns_the_fallback_when_the_body_panics() {
    let value = com_entry("test::body_returns", || 0_u32, || 7);
    assert_eq!(value, 7, "a successful COM body returns its result");

    let caught = com_entry("test::body_panics", || 0_u32, || panic!("boom"));
    assert_eq!(caught, 0, "a COM entry converts a panic into its fallback");
}
