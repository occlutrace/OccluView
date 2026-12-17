use super::decode;

#[test]
fn the_standard_alphabet_decodes() {
    assert_eq!(decode("").as_deref(), Some([].as_slice()));
    assert_eq!(decode("Zg==").as_deref(), Some(b"f".as_slice()));
    assert_eq!(decode("Zm8=").as_deref(), Some(b"fo".as_slice()));
    assert_eq!(decode("Zm9v").as_deref(), Some(b"foo".as_slice()));
    assert_eq!(decode("Zm9vYg==").as_deref(), Some(b"foob".as_slice()));
    assert_eq!(decode("Zm9vYmE=").as_deref(), Some(b"fooba".as_slice()));
    assert_eq!(decode("Zm9vYmFy").as_deref(), Some(b"foobar".as_slice()));
    assert_eq!(
        decode("/wCA").as_deref(),
        Some([0xff, 0x00, 0x80].as_slice())
    );
}

#[test]
fn malformed_input_is_refused_rather_than_guessed() {
    assert_eq!(decode("Zm9vYmFy!"), None, "an outside-alphabet byte");
    assert_eq!(
        decode("Zh=="),
        None,
        "a non-canonical tail: the bits the byte does not use must be zero"
    );
    assert_eq!(decode("Zm9="), None, "a non-canonical three-sextet tail");
    assert_eq!(decode("Zm9vYmF"), None, "an incomplete group");
    assert_eq!(decode("Zg==Zg=="), None, "data after padding");
    assert_eq!(decode("Zg="), None, "too little padding");
    assert_eq!(
        decode("Zm9v\nYmFy"),
        Some(b"foobar".to_vec()),
        "line breaks inside the payload are how the comment wraps it"
    );
}
