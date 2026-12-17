use super::remember_token;

#[test]
fn raise_token_keeps_only_the_most_recent_provenance() {
    let mut slot: Option<String> = None;
    assert!(slot.take().is_none());
    remember_token(&mut slot, None);
    assert!(slot.take().is_none());
    remember_token(&mut slot, Some("first".to_string()));
    remember_token(&mut slot, Some("second".to_string()));
    assert_eq!(slot.take().as_deref(), Some("second"));
    assert!(slot.take().is_none());
}
