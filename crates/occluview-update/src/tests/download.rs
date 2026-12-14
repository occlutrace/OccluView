use super::support::{serve_once, sign, test_keypair};
use crate::download::{
    agent, check_with, download_with, fetch_bytes, read_artifact, sha256_hex, stream_and_verify,
    ArtifactVerification,
};
use crate::install::verify_installer_with;
use crate::{AvailableUpdate, PlatformArtifact, UpdateError};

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
                result.is_err(),
                "the signed prefix is not the complete response"
            );
        } else {
            assert!(
                result.is_ok(),
                "exactly-at-limit installers remain valid: {result:?}"
            );
        }
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn an_installer_larger_than_the_artifact_limit_is_refused_before_reading() {
    let path = std::env::temp_dir().join(format!(
        "occluview-artifact-cap-{}.bin",
        std::process::id()
    ));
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
    let _ = std::fs::remove_file(path);
}

/// A newer schema is refused because existing fields may have changed meaning.
#[test]
fn a_manifest_declaring_a_newer_schema_is_refused() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"schema": 2, "version": "9.9.9", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let result = check_with(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0");
    assert!(
        matches!(result, Err(UpdateError::BadManifest(_))),
        "a newer schema must be refused, got {result:?}"
    );
}

#[test]
fn check_announces_release_without_platform_artifact() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"version": "9.9.9", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");

    let update = check_with(&manifest_url, &sig_url, &[pubkey.as_str()], "0.1.0")
        .expect("check succeeds")
        .expect("newer version must be announced even without a platform asset");
    assert!(!update.downloadable());
    assert!(update.url().is_none());
    assert!(matches!(
        download_with(
            &update,
            &[pubkey.as_str()],
            &std::env::temp_dir(),
            &mut |_, _| {}
        ),
        Err(UpdateError::NoPlatformAsset)
    ));
}

#[test]
fn manifest_fetch_accepts_the_limit_and_rejects_larger_bodies() {
    let at_limit = serve_once(b"abc".to_vec(), "/at-limit");
    assert_eq!(
        fetch_bytes(&agent(), &at_limit, 3).expect("body at limit"),
        b"abc"
    );

    let over_limit = serve_once(b"abcd".to_vec(), "/over-limit");
    assert!(matches!(
        fetch_bytes(&agent(), &over_limit, 3),
        Err(UpdateError::Http(_))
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
    let installer = download_with(&update, &[pubkey.as_str()], &dir, &mut |done, _| {
        last_progress = done;
    })
    .expect("verified download succeeds");
    assert!(installer.ends_with("OccluView-9.9.9.msi"));
    assert_eq!(last_progress, payload.len() as u64);
    assert_eq!(std::fs::read(&installer).expect("read artifact"), payload);
    let _ = std::fs::remove_dir_all(&dir);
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

    let result = download_with(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
    assert!(matches!(result, Err(UpdateError::BadHash)));
    assert!(!dir.join("OccluView-9.9.9.msi.partial").exists());
    let _ = std::fs::remove_dir_all(&dir);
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

    let result = download_with(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
    assert!(matches!(result, Err(UpdateError::BadSignature)));
    assert!(!dir.join("OccluView-9.9.9.msi.partial").exists());
    let _ = std::fs::remove_dir_all(&dir);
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

        let outcome = check_with(&manifest_url, &sig_url, &[pubkey.as_str()], current)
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

    let update = check_with(&manifest_url, &sig_url, &[pubkey.as_str()], "1.2.3")
        .expect("check succeeds")
        .expect("1.2.4 is newer than 1.2.3");
    assert_eq!(update.version, semver::Version::new(1, 2, 4));
}

#[test]
fn build_metadata_does_not_make_the_running_release_an_update() {
    let (keypair, pubkey) = test_keypair();
    let manifest = br#"{"version": "1.2.3+z", "platforms": {}}"#.to_vec();
    let signature = sign(&keypair, &manifest).into_bytes();
    let manifest_url = serve_once(manifest, "/latest.json");
    let sig_url = serve_once(signature, "/latest.json.minisig");
    let result = check_with(&manifest_url, &sig_url, &[pubkey.as_str()], "1.2.3+a")
        .expect("signed manifest");
    assert!(
        result.is_none(),
        "build metadata does not change release precedence"
    );
}

#[test]
fn download_refuses_an_artifact_url_that_is_not_a_plain_file_name() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"fake installer bytes".to_vec();
    let dir = std::env::temp_dir().join(format!("occluview-update-badname-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the download directory");

    for path in ["/", "/..", "/.", "/a:b.msi", "/a\\b.msi"] {
        let update = AvailableUpdate {
            version: semver::Version::new(9, 9, 9),
            notes: None,
            artifact: Some(PlatformArtifact {
                url: serve_once(payload.clone(), path),
                signature: sign(&keypair, &payload),
                sha256: sha256_hex(&payload),
            }),
        };
        let result = download_with(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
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
    let _ = std::fs::remove_dir_all(&dir);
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

    let result = download_with(&update, &[pubkey.as_str()], &dir, &mut |_, _| {});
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
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("create the test directory");

    for mode in [0o777, 0o757, 0o727] {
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

    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn a_symlinked_download_directory_is_refused() {
    let base = std::env::temp_dir().join(format!("occluview-update-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("real")).expect("create the target");

    let link = base.join("link");
    std::os::unix::fs::symlink(base.join("real"), &link).expect("create the symlink");

    let error = crate::download::prepare_download_dir(&link)
        .expect_err("a symlink can point anywhere, including somewhere writable");
    assert!(
        matches!(error, UpdateError::UnsafeDownloadDir(_)),
        "{error}"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn an_installer_swapped_after_download_is_caught_before_launch() {
    let (keypair, pubkey) = test_keypair();
    let payload = b"the installer that was verified";
    let signature = sign(&keypair, payload);
    let update = AvailableUpdate {
        version: semver::Version::new(9, 9, 9),
        notes: None,
        artifact: Some(PlatformArtifact {
            url: "https://example.invalid/occluview.deb".to_string(),
            signature,
            sha256: sha256_hex(payload),
        }),
    };

    let dir = std::env::temp_dir().join(format!("occluview-update-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the test directory");
    let installer = dir.join("occluview.deb");

    std::fs::write(&installer, payload).expect("write the verified installer");
    verify_installer_with(&update, &[pubkey.as_str()], &installer)
        .expect("the file that was downloaded verifies");

    std::fs::write(&installer, b"something else entirely").expect("swap the installer");
    let error = verify_installer_with(&update, &[pubkey.as_str()], &installer)
        .expect_err("a swapped installer must not reach the package installer");
    assert!(
        matches!(error, UpdateError::BadHash | UpdateError::BadSignature),
        "expected the swap to be caught, got {error}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
