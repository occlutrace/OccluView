//! Verification-path tests for signatures, versions, manifests, downloads, and installer handoff.

use super::*;

mod download;
mod errors;
mod install;
mod manifest;
mod signature_verification;
mod support;

use crate::signature::verify_signature;
use self::support::{sign, test_keypair};

#[test]
fn every_shipped_key_is_usable_and_the_release_key_is_among_them() {
    for key in UPDATE_PUBKEYS {
        assert!(
            minisign_verify::PublicKey::from_base64(key).is_ok(),
            "a shipped key does not parse, so nothing signed with it can ever \
             be accepted: {key}"
        );
    }
    assert!(
        UPDATE_PUBKEYS.contains(&UPDATE_PUBKEY),
        "releases are signed with UPDATE_PUBKEY; dropping it from the accepted \
         list leaves CI green and every installed copy refusing the update"
    );

    let published = include_str!("../../../occluview.pub");
    let published = published
        .lines()
        .find(|line| !line.starts_with("untrusted comment:") && !line.trim().is_empty())
        .map(str::trim)
        .expect("the published key file contains a public-key line");
    assert_eq!(
        UPDATE_PUBKEY, published,
        "the compiled-in key and occluview.pub have drifted; whichever is \
         wrong, installed copies and the release page now disagree about who \
         signs releases"
    );

    let (keypair, _) = test_keypair();
    let message = b"manifest payload";
    let stranger = sign(&keypair, message);
    assert!(
        matches!(
            verify_signature(UPDATE_PUBKEYS, message, stranger.as_bytes()),
            Err(UpdateError::BadSignature)
        ),
        "the shipped list must reject a signature it has no key for"
    );
}
