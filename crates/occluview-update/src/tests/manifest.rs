use crate::download::parse_version;
use crate::{Manifest, UpdateError, MANIFEST_SCHEMA, PLATFORM, PUBLISHED_PLATFORMS};

#[test]
fn platform_key_tracks_the_running_os_and_architecture() {
    let expected = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x86_64",
        ("linux", "x86_64") => "linux-x86_64",
        ("macos", "aarch64") => "macos-aarch64",
        _ => "unsupported",
    };
    assert_eq!(PLATFORM, expected);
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

/// A generated manifest parses and its platform keys match `PUBLISHED_PLATFORMS`.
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

#[test]
fn a_manifest_without_a_schema_field_is_read_as_the_current_schema() {
    let legacy = br#"{"version": "1.2.4", "platforms": {}}"#;
    let manifest: Manifest = serde_json::from_slice(legacy).expect("a pre-schema manifest parses");
    assert_eq!(manifest.schema, MANIFEST_SCHEMA);
}

#[test]
fn unknown_manifest_fields_do_not_break_the_parser() {
    let extended = br#"{"schema": 1, "version": "1.3.0", "platforms": {}, "future": 7}"#;
    let manifest: Manifest = serde_json::from_slice(extended).expect("an unknown field is ignored");
    assert_eq!(manifest.version, "1.3.0");
}
