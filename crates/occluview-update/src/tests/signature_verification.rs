use super::support::{sign, test_keypair};
use crate::signature::verify_signature;
use crate::UpdateError;

#[test]
fn signature_roundtrip_accepts_signed_and_rejects_tampered() {
    let (keypair, pubkey) = test_keypair();
    let message = b"manifest payload";
    let signature = sign(&keypair, message);

    assert!(verify_signature(&[pubkey.as_str()], message, signature.as_bytes()).is_ok());
    assert!(matches!(
        verify_signature(
            &[pubkey.as_str()],
            b"tampered payload",
            signature.as_bytes()
        ),
        Err(UpdateError::BadSignature)
    ));
    let (_, other_pubkey) = test_keypair();
    assert!(matches!(
        verify_signature(&[other_pubkey.as_str()], message, signature.as_bytes()),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn a_malformed_signature_is_refused() {
    let (_, pubkey) = test_keypair();
    let message = b"manifest payload";
    assert!(matches!(
        verify_signature(&[pubkey.as_str()], message, b"not a minisign signature"),
        Err(UpdateError::BadSignature)
    ));
    assert!(matches!(
        verify_signature(&[pubkey.as_str()], message, &[0xff]),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn an_unparseable_trusted_key_is_skipped_without_blocking_a_valid_one() {
    let (keypair, pubkey) = test_keypair();
    let message = b"manifest payload";
    let signature = sign(&keypair, message);

    assert!(
        verify_signature(
            &["not a minisign key", pubkey.as_str()],
            message,
            signature.as_bytes()
        )
        .is_ok()
    );
    assert!(matches!(
        verify_signature(&["not a minisign key"], message, signature.as_bytes()),
        Err(UpdateError::BadSignature)
    ));
}

#[test]
fn any_trusted_key_verifies_and_an_untrusted_one_does_not() {
    let (current, current_pubkey) = test_keypair();
    let (next, next_pubkey) = test_keypair();
    let (_stranger_key, stranger_pubkey) = test_keypair();
    let message = b"manifest bytes";
    let signature = sign(&current, message);

    let trusted = [current_pubkey.as_str(), next_pubkey.as_str()];
    assert!(verify_signature(&trusted, message, signature.as_bytes()).is_ok());

    let signature_from_next = sign(&next, message);
    assert!(verify_signature(&trusted, message, signature_from_next.as_bytes()).is_ok());

    assert!(matches!(
        verify_signature(&[stranger_pubkey.as_str()], message, signature.as_bytes()),
        Err(UpdateError::BadSignature)
    ));
    assert!(matches!(
        verify_signature(&trusted, b"tampered", signature.as_bytes()),
        Err(UpdateError::BadSignature)
    ));
    assert!(matches!(
        verify_signature(&[], message, signature.as_bytes()),
        Err(UpdateError::BadSignature)
    ));
}
