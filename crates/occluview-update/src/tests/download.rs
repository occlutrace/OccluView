//! Download and verification tests over local HTTP fixtures.

use super::support::{serve_once, sign, test_keypair};
use crate::download::{
    ArtifactVerification, artifact_agent, artifact_file_name, check_with_plain_http,
    download_with_plain_http, metadata_agent, read_artifact, sha256_hex, stream_and_verify,
};
use crate::{AvailableUpdate, MAX_ARTIFACT_BYTES, METADATA_TIMEOUT, PlatformArtifact, UpdateError};

#[test]
fn artifact_download_is_not_capped_by_the_manifest_timeout() {
    assert!(
        artifact_agent()
            .config()
            .timeouts()
            .global
            .expect("artifact downloads have an end-to-end bound")
            >= std::time::Duration::from_secs(MAX_ARTIFACT_BYTES / 300_000),
        "512 MiB at 300 kB/s is about 30 minutes"
    );
    assert_eq!(
        metadata_agent().config().timeouts().global,
        Some(METADATA_TIMEOUT),
        "the manifest agent keeps its metadata bound"
    );
    assert!(
        artifact_agent().config().https_only() && metadata_agent().config().https_only(),
        "production updater agents reject plain HTTP"
    );
}

#[test]
fn artifact_limit_rejects_a_signed_prefix_of_an_oversized_body() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"installer";
    let artifact = PlatformArtifact {
        url: "https://example.invalid/installer.bin".to_string(),
        signature: sign(&keypair, payload),
        sha256: sha256_hex(payload),
    };
    let path = std::env::temp_dir().join(format!(
        "occluview-artifact-limit-{}.partial",
        std::process::id()
    ));
    for bytes in [payload.to_vec(), [payload.as_slice(), b"extra"].concat()] {
        let oversized = bytes.len() > payload.len();
        let response = ureq::http::Response::new(ureq::Body::builder().data(bytes));
        let result = stream_and_verify(
            response,
            &path,
            ArtifactVerification {
                artifact: &artifact,
                pubkeys: &[pubkey.as_str()],
                max_bytes: payload.len() as u64,
            },
            &mut |_, _| {},
        );
        if oversized {
            assert!(
                matches!(&result, Err(UpdateError::ArtifactTooLarge)),
                "the signed prefix is not the complete response: {result:?}"
            );
        } else {
            assert!(
                result.is_ok(),
                "exactly-at-limit installers remain valid: {result:?}"
            );
        }
    }
    drop(std::fs::remove_file(path));
}

#[test]
fn an_installer_larger_than_the_artifact_limit_is_refused_before_reading() {
    let path =
        std::env::temp_dir().join(format!("occluview-artifact-cap-{}.bin", std::process::id()));
    std::fs::write(&path, [1u8, 2, 3, 4]).expect("write an oversized artifact");
    assert!(matches!(
        read_artifact(&path, 3),
        Err(UpdateError::ArtifactTooLarge)
    ));

    std::fs::write(&path, [1u8, 2, 3]).expect("write an artifact at the limit");
    assert_eq!(
        read_artifact(&path, 3).expect("read the artifact"),
        vec![1u8, 2, 3]
    );
    drop(std::fs::remove_file(path));
}

#[test]
fn check_announces_release_without_platform_artifact() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"version": "9.9.9", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let update = check_with_plain_http(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0")
        .expect("check succeeds")
        .expect("newer version must be announced even without a platform asset");
    assert!(!update.downloadable());
    assert!(update.url().is_none());
    assert!(matches!(
        download_with_plain_http(
            &update,
            &[pubkey.as_str()],
            &std::env::temp_dir(),
            &mut |_, _| {}
        ),
        Err(UpdateError::NoPlatformAsset)
    ));
}

#[test]
fn download_verifies_hash_and_signature_end_to_end() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"fake installer bytes".to_vec();
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: serve_once(payload.clone(), "/OccluView-9.9.9.msi"),
            signature: sign(&keypair, &payload),
            sha256: sha256_hex(&payload),
        }),
    };
    let dir = std::env::temp_dir().join(format!("occluview-update-test-{}", std::process::id()));

    let mut last_progress = 0;
    let installer = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |done, _| {
        last_progress = done;
    })
    .expect("verified download succeeds");
    assert!(installer.ends_with("OccluView-9.9.9.msi"));
    assert_eq!(last_progress, payload.len() as u64);
    assert_eq!(std::fs::read(&installer).expect("read artifact"), payload);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn a_download_replaces_an_existing_artifact_of_the_same_name() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"replacement installer bytes".to_vec();
    let dir = std::env::temp_dir().join(format!("occluview-update-replace-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    crate::download::prepare_download_dir(&dir).expect("create the download directory");
    let previous = dir.join("OccluView-9.9.9.msi");
    std::fs::write(&previous, b"stale installer").expect("write the stale artifact");

    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: serve_once(payload.clone(), "/OccluView-9.9.9.msi"),
            signature: sign(&keypair, &payload),
            sha256: sha256_hex(&payload),
        }),
    };

    let installer = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |_, _| {})
        .expect("download over the stale artifact");
    assert_eq!(
        std::fs::read(&installer).expect("read the artifact"),
        payload
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn download_rejects_hash_mismatch_and_removes_partial() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"fake installer bytes".to_vec();
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: serve_once(payload.clone(), "/OccluView-9.9.9.msi"),
            signature: sign(&keypair, &payload),
            sha256: "0".repeat(64),
        }),
    };
    let dir = std::env::temp_dir().join(format!("occluview-update-badhash-{}", std::process::id()));

    let result = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
    assert!(matches!(result, Err(UpdateError::BadHash)));
    assert!(!dir.join("OccluView-9.9.9.msi.partial").exists());
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn download_rejects_bad_signature_and_removes_partial() {
    let (_keypair, pubkey) = test_keypair();
    let (wrong_keypair, _wrong_pubkey) = test_keypair();
    let payload = b"fake installer bytes".to_vec();
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: serve_once(payload.clone(), "/OccluView-9.9.9.msi"),
            signature: sign(&wrong_keypair, &payload),
            sha256: sha256_hex(&payload),
        }),
    };
    let dir = std::env::temp_dir().join(format!("occluview-update-badsig-{}", std::process::id()));

    let result = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
    assert!(matches!(result, Err(UpdateError::BadSignature)));
    assert!(!dir.join("OccluView-9.9.9.msi.partial").exists());
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn download_refuses_an_artifact_url_that_is_not_a_plain_file_name() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"fake installer bytes".to_vec();
    let dir = std::env::temp_dir().join(format!("occluview-update-badname-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).expect("create the download directory");

    for path in ["/", "/..", "/.", "/a:b.msi", "/a\\b.msi"] {
        let update = AvailableUpdate {
            version: semver::Version::new(9, 9, 9),
            notes: None,
            artifact: Some(PlatformArtifact {
                url: format!("https://example.invalid{path}"),
                signature: sign(&keypair, &payload),
                sha256: sha256_hex(&payload),
            }),
        };
        let result = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
        assert!(
            matches!(result, Err(UpdateError::BadManifest(_))),
            "artifact path {path:?} should be rejected, got {result:?}"
        );
    }

    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path().display().to_string())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        leftovers.is_empty(),
        "a rejected artifact name must leave nothing behind: {leftovers:?}"
    );
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn artifact_file_name_reads_the_url_path_without_query_or_fragment() {
    assert_eq!(
        artifact_file_name("https://example.invalid/OccluView-9.9.9.msi?token=a/b#frag"),
        Some("OccluView-9.9.9.msi")
    );
    assert_eq!(artifact_file_name("https://example.invalid"), None);
    assert_eq!(artifact_file_name("https://example.invalid?token=x"), None);
    assert_eq!(artifact_file_name("https://example.invalid/."), None);
    assert_eq!(artifact_file_name("https://example.invalid/.."), None);
    assert_eq!(artifact_file_name("https://example.invalid/a:b"), None);
}

#[test]
fn an_invalid_artifact_name_is_rejected_before_the_transfer_starts() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"installer";
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: "http://127.0.0.1:9/..".to_string(),
            signature: sign(&keypair, payload),
            sha256: sha256_hex(payload),
        }),
    };
    let dir = std::env::temp_dir().join(format!(
        "occluview-update-badname-transfer-{}",
        std::process::id()
    ));

    let result = download_with_plain_http(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
    assert!(
        matches!(result, Err(UpdateError::BadManifest(_))),
        "the name is rejected before a connection is attempted, got {result:?}"
    );
}

/// A directory other accounts can write to is refused, and a new one is created
/// owner-only.
#[cfg(unix)]
#[test]
fn a_group_or_world_writable_download_directory_is_refused() {
    use std::os::unix::fs::PermissionsExt;

    let base = std::env::temp_dir().join(format!("occluview-update-dir-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&base));
    std::fs::create_dir_all(&base).expect("create the test directory");

    for mode in [0o777, 0o757, 0o727, 0o770] {
        let shared = base.join(format!("shared-{mode:o}"));
        std::fs::create_dir_all(&shared).expect("create the shared directory");
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(mode))
            .expect("set the shared mode");

        let error = crate::download::prepare_download_dir(&shared)
            .expect_err("a directory other accounts can write to must be refused");
        assert!(
            matches!(error, UpdateError::UnsafeDownloadDir(_)),
            "expected a refusal, got {error}"
        );
    }

    let private = base.join("private");
    crate::download::prepare_download_dir(&private).expect("a fresh directory is created private");
    let mode = std::fs::metadata(&private)
        .expect("the directory exists")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        mode, 0o700,
        "a directory created here must exclude everyone else"
    );
    crate::download::prepare_download_dir(&private).expect("and is accepted on the next run");

    drop(std::fs::remove_dir_all(&base));
}

#[cfg(unix)]
#[test]
fn a_symlinked_download_directory_is_refused() {
    let base = std::env::temp_dir().join(format!("occluview-update-link-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&base));
    std::fs::create_dir_all(base.join("real")).expect("create the target");

    let link = base.join("link");
    std::os::unix::fs::symlink(base.join("real"), &link).expect("create the symlink");

    let error = crate::download::prepare_download_dir(&link)
        .expect_err("a symlink can point anywhere, including somewhere writable");
    assert!(
        matches!(error, UpdateError::UnsafeDownloadDir(_)),
        "{error}"
    );

    drop(std::fs::remove_dir_all(&base));
}

#[cfg(unix)]
#[test]
fn a_regular_file_at_the_download_directory_path_is_refused() {
    let path = std::env::temp_dir().join(format!("occluview-update-file-{}", std::process::id()));
    drop(std::fs::remove_file(&path));
    std::fs::write(&path, b"not a directory").expect("write a regular file");

    let error = crate::download::prepare_download_dir(&path)
        .expect_err("a download directory path that is a file must be refused");
    assert!(
        matches!(error, UpdateError::UnsafeDownloadDir(_)),
        "{error}"
    );

    drop(std::fs::remove_file(&path));
}

#[cfg(unix)]
#[test]
fn an_unsafe_download_directory_is_refused_before_the_transfer() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"installer";
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: "https://[::1/x.msi".to_string(),
            signature: sign(&keypair, payload),
            sha256: sha256_hex(payload),
        }),
    };

    let base = std::env::temp_dir().join(format!("occluview-update-order-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&base));
    std::fs::create_dir_all(base.join("real")).expect("create the target");
    let link = base.join("link");
    std::os::unix::fs::symlink(base.join("real"), &link).expect("create the symlink");

    let result = download_with_plain_http(&update, &[pubkey.as_str()], &link, &mut |_, _| {});
    assert!(
        matches!(&result, Err(UpdateError::UnsafeDownloadDir(_))),
        "the destination must be validated before the transfer, got {result:?}"
    );

    drop(std::fs::remove_dir_all(&base));
}
