//! Manifest schema, version parsing and platform key tests.

use super::support::{serve_once, sign, test_keypair};
use crate::download::{
    check_with_plain_http, fetch_bytes, parse_version, plain_http_metadata_agent,
};
use crate::{MANIFEST_SCHEMA, Manifest, PLATFORM, PUBLISHED_PLATFORMS, UpdateError};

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
fn version_parsing_trims_surrounding_whitespace() {
    assert_eq!(
        parse_version("  v1.2.3\n").expect("whitespace around a version"),
        semver::Version::new(1, 2, 3)
    );
}

#[test]
fn version_parsing_rejects_a_repeated_v_prefix() {
    assert!(matches!(
        parse_version("vv1.2.3"),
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

/// The release script emits the schema, platform keys, URLs and signatures the
/// client reads.
#[cfg(unix)]
#[test]
fn write_latest_json_script_emits_the_published_platform_keys() {
    let directory = std::env::temp_dir().join(format!(
        "occluview-write-latest-json-{}",
        std::process::id()
    ));
    drop(std::fs::remove_dir_all(&directory));
    std::fs::create_dir_all(&directory).expect("create the script directory");
    let signature = "untrusted comment: signature\nRWS1\n";
    let windows_signature = directory.join("win.minisig");
    let linux_signature = directory.join("deb.minisig");
    let macos_signature = directory.join("pkg.minisig");
    for path in [&windows_signature, &linux_signature, &macos_signature] {
        std::fs::write(path, signature).expect("write a signature file");
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("scripts/write-latest-json.py");
    let output = directory.join("latest.json");
    let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let run = |macos: bool| {
        let mut command = std::process::Command::new("python3");
        command
            .arg(script.as_path())
            .args(["1.3.0", "v1.3.0", "Win.msi", digest])
            .arg(windows_signature.as_path())
            .args(["OccluView-Linux.deb", digest])
            .arg(linux_signature.as_path());
        if macos {
            command
                .args(["OccluView-macOS-AppleSilicon.pkg", digest])
                .arg(macos_signature.as_path());
        }
        let result = command
            .arg("--output")
            .arg(output.as_path())
            .output()
            .expect("run write-latest-json.py");
        assert!(
            result.status.success(),
            "write-latest-json.py failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Manifest>(&std::fs::read(&output).expect("read latest.json"))
            .expect("latest.json parses")
    };

    let manifest = run(true);
    assert_eq!(manifest.schema, MANIFEST_SCHEMA);
    assert_eq!(manifest.version, "1.3.0");
    let mut keys: Vec<&str> = manifest.platforms.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut published = PUBLISHED_PLATFORMS.to_vec();
    published.sort_unstable();
    assert_eq!(
        keys, published,
        "write-latest-json.py must emit every published platform key"
    );
    for (platform, name) in [
        ("windows-x86_64", "Win.msi"),
        ("linux-x86_64", "OccluView-Linux.deb"),
        ("macos-aarch64", "OccluView-macOS-AppleSilicon.pkg"),
    ] {
        let artifact = manifest.platforms.get(platform).expect("platform entry");
        assert_eq!(
            artifact.url,
            format!("https://github.com/occlutrace/OccluView/releases/download/v1.3.0/{name}")
        );
        assert_eq!(artifact.signature, signature);
        assert_eq!(artifact.sha256, digest);
    }

    let manifest = run(false);
    let mut keys: Vec<&str> = manifest.platforms.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["linux-x86_64", "windows-x86_64"]);
    std::fs::remove_dir_all(&directory).expect("remove the script directory");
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

/// A newer schema is refused because existing fields may have changed meaning.
#[test]
fn a_manifest_declaring_a_newer_schema_is_refused() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"schema": 2, "version": "9.9.9", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let result = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0");
    assert!(
        matches!(result, Err(UpdateError::BadManifest(_))),
        "a newer schema must be refused, got {result:?}"
    );
}

#[test]
fn a_manifest_declaring_schema_zero_is_refused() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"schema": 0, "version": "9.9.9", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let result = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0");
    assert!(
        matches!(result, Err(UpdateError::BadManifest(_))),
        "schema 0 is not a supported manifest, got {result:?}"
    );
}

#[test]
fn an_untrusted_manifest_signature_is_refused_before_the_body_is_parsed() {
    let (signer, _) = test_keypair();
    let (_, trusted_pubkey) = test_keypair();
    let manifest = b"not a manifest".to_vec();
    let signature = sign(&signer, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let result =
        check_with_plain_http(&manifest_url, &sig_url, &[trusted_pubkey.as_str()], "0.1.0");
    assert!(
        matches!(result, Err(UpdateError::BadSignature)),
        "an untrusted manifest signature must be refused before parsing, got {result:?}"
    );
}

#[test]
fn manifest_fetch_accepts_the_limit_and_rejects_larger_bodies() {
    let at_limit = serve_once(b"abc".to_vec(), "/at-limit");
    assert_eq!(
        fetch_bytes(&plain_http_metadata_agent(), &at_limit, 3).expect("body at limit"),
        b"abc"
    );

    let over_limit = serve_once(b"abcd".to_vec(), "/over-limit");
    assert!(matches!(
        fetch_bytes(&plain_http_metadata_agent(), &over_limit, 3),
        Err(UpdateError::Http(_))
    ));
}

#[test]
fn check_refuses_to_offer_the_running_version_or_an_older_one() {
    let (keypair, pubkey) = test_keypair();
    for (manifest_version, current) in [("1.2.3", "1.2.3"), ("1.2.3", "1.2.4"), ("1.2.3", "2.0.0")]
    {
        let manifest =
            format!(r#"{{"version": "{manifest_version}", "platforms": {{}}}}"#).into_bytes();
        let signature = sign(&keypair, &manifest).into_bytes();
        let manifest_url = serve_once(manifest, "/latest.json");
        let sig_url = serve_once(signature, "/latest.json.minisig");

        let outcome = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], current)
            .expect("check succeeds");
        assert!(
            outcome.is_none(),
            "manifest {manifest_version} must not be offered to a {current} install"
        );
    }
}

#[test]
fn check_still_offers_a_genuinely_newer_version() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"version": "1.2.4", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let update = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "1.2.3")
        .expect("check succeeds")
        .expect("1.2.4 is newer than 1.2.3");
    assert_eq!(update.version, semver::Version::new(1, 2, 4));
}

#[test]
fn check_with_attaches_the_running_platform_artifact_with_a_lowercase_hash() {
    let (keypair, pubkey) = test_keypair();
    let manifest = format!(
        r#"{{"version": "9.9.9", "platforms": {{"{PLATFORM}": {{"url": "https://example.invalid/OccluView-9.9.9.msi", "signature": "sig", "sha256": "AB12"}}}}}}"#
    )
    .into_bytes();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let update = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0")
        .expect("check succeeds")
        .expect("9.9.9 is newer than 0.1.0");
    assert!(update.downloadable());
    assert_eq!(
        update.url(),
        Some("https://example.invalid/OccluView-9.9.9.msi")
    );
    assert_eq!(update.artifact.expect("platform artifact").sha256, "ab12");
}

#[test]
fn build_metadata_does_not_make_the_running_release_an_update() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"version": "1.2.3+z", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");
    let result = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "1.2.3+a")
        .expect("signed manifest");
    assert!(
        result.is_none(),
        "build metadata does not change release precedence"
    );
}
