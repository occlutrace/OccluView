use super::support::{sign, test_keypair};
use crate::download::{parse_version, verify_signature};
use crate::{Manifest, UpdateError, MANIFEST_SCHEMA, PUBLISHED_PLATFORMS};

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
fn version_parsing_accepts_v_prefix_and_rejects_garbage() {
    assert_eq!(
        parse_version("v1.2.3").expect("v-prefixed"),
        semver::Version::new(1, 2, 3)
    );
    assert_eq!(
        parse_version("0.1.14").expect("plain"),
        semver::Version::new(0, 1, 14)
    );
    assert!(matches!(
        parse_version("latest"),
        Err(UpdateError::BadManifest(_))
    ));
}

#[test]
fn manifest_parses_platform_entries() {
    let manifest: Manifest = serde_json::from_str(
        r#"{
            "version": "0.2.0",
            "notes": "fixes",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://example.invalid/OccluView-0.2.0-x86_64.msi",
                    "signature": "sig",
                    "sha256": "AB12"
                }
            }
        }"#,
    )
    .expect("manifest parses");
    assert_eq!(manifest.version, "0.2.0");
    assert_eq!(manifest.notes.as_deref(), Some("fixes"));
    assert!(manifest.platforms.contains_key("windows-x86_64"));
}

/// The manifest `scripts/write-latest-json.py` writes must parse in the client,
/// and the platform keys it publishes must be the ones this client knows.
#[test]
fn a_generated_manifest_round_trips_through_the_client_parser() {
    let generated = r#"{
        "schema": 1,
        "version": "1.3.0",
        "notes": "OccluView v1.3.0 — see the GitHub release for details.",
        "platforms": {
            "windows-x86_64": {
                "url": "https://github.com/occlutrace/OccluView/releases/download/v1.3.0/OccluView-Windows-Setup.msi",
                "signature": "untrusted comment: signature\nRWS1\n",
                "sha256": "ab12"
            },
            "linux-x86_64": {
                "url": "https://github.com/occlutrace/OccluView/releases/download/v1.3.0/OccluView-Linux.deb",
                "signature": "untrusted comment: signature\nRWS2\n",
                "sha256": "cd34"
            },
            "macos-aarch64": {
                "url": "https://github.com/occlutrace/OccluView/releases/download/v1.3.0/OccluView-macOS-AppleSilicon.pkg",
                "signature": "untrusted comment: signature\nRWS3\n",
                "sha256": "ef56"
            }
        }
    }"#;
    let manifest: Manifest =
        serde_json::from_str(generated).expect("the generated manifest parses");
    assert_eq!(manifest.schema, MANIFEST_SCHEMA);
    assert_eq!(manifest.version, "1.3.0");
    assert!(manifest.notes.is_some());
    let mut keys: Vec<&str> = manifest.platforms.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut published = PUBLISHED_PLATFORMS.to_vec();
    published.sort_unstable();
    assert_eq!(
        keys, published,
        "scripts/write-latest-json.py and PUBLISHED_PLATFORMS have drifted"
    );
}

/// A manifest written before the schema field existed still parses, so this
/// client keeps offering releases published by an older workflow.
#[test]
fn a_manifest_without_a_schema_field_is_read_as_the_current_schema() {
    let legacy = br#"{"version": "1.2.4", "platforms": {}}"#;
    let manifest: Manifest = serde_json::from_slice(legacy).expect("a pre-schema manifest parses");
    assert_eq!(manifest.schema, MANIFEST_SCHEMA);
}

/// Fields this client does not know are ignored, so a later release can add an
/// optional field without making the manifest unreadable.
#[test]
fn unknown_manifest_fields_do_not_break_the_parser() {
    let extended = br#"{"schema": 1, "version": "1.3.0", "platforms": {}, "future": 7}"#;
    let manifest: Manifest = serde_json::from_slice(extended).expect("an unknown field is ignored");
    assert_eq!(manifest.version, "1.3.0");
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
