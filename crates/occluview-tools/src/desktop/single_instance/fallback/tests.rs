//! Tests for the disk fallback single-instance request queue.

#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::*;

#[test]
fn fallback_queue_reads_reject_files_just_over_the_protocol_limit() -> Result<()> {
    let path = std::env::temp_dir().join(format!(
        "occluview-bounded-queue-read-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    std::fs::write(&path, vec![0u8; MAX_REQUEST_BYTES + 1])?;

    let result = read_bounded_file(&path, MAX_REQUEST_BYTES);

    assert!(result.is_err(), "an oversized queue file must be rejected");
    let Err(error) = result else {
        panic!("required test setup or expected result was missing");
    };
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    std::fs::remove_file(path)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn local_startup_queue_publishes_native_paths_without_a_peer_probe() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-local-native-queue-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
            b"/tmp/finder-\xff.stl".to_vec(),
        ))],
        activation_token: None,
    };
    let payload = serialize_request(&request)?;

    publish_new_open_request_in(&dir, &payload)?;

    let entries = std::fs::read_dir(&dir)?
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].extension().and_then(|ext| ext.to_str()),
        Some("open")
    );
    let queued = take_open_requests_in(&dir);
    assert_eq!(queued.len(), 1);
    assert_eq!(
        queued[0].request.paths[0].as_os_str().as_bytes(),
        request.paths[0].as_os_str().as_bytes()
    );
    assert!(queued[0].native_delivery.is_some());
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_disk_request_is_visible_only_after_its_payload_is_complete() -> Result<()> {
    use std::io::Write;

    let base =
        std::env::temp_dir().join(format!("occluview-request-publish-{}", std::process::id()));
    let dir = base.join(unique_request_id());
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("request.open");
    let request = OpenRequest {
        paths: vec![PathBuf::from("/tmp/scan.stl")],
        activation_token: Some("launch-token".to_owned()),
    };
    let payload = serialize_request(&request)?;
    publish_request_file(&path, &payload, |writing_path, bytes| {
        let mut file = std::fs::File::create(writing_path)?;
        file.write_all(&bytes[..4])?;
        assert!(
            take_open_requests_in(&dir).is_empty(),
            "unfinished requests stay hidden"
        );
        assert!(
            writing_path.exists(),
            "a poll must not delete a request still being written"
        );
        file.write_all(&bytes[4..])
    })?;
    let received = take_open_requests_in(&dir);
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].request.paths, request.paths);
    assert_eq!(
        received[0].request.activation_token,
        request.activation_token
    );
    assert!(
        take_open_requests_in(&dir).is_empty(),
        "a request is delivered once"
    );
    std::fs::remove_dir_all(base)?;
    Ok(())
}

#[test]
fn disk_probe_ack_is_nonce_bound_and_published_before_probe_removal() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-probe-ack-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    std::fs::create_dir_all(&dir)?;
    let nonce = "probe-123-45";
    let probe_path = dir.join(format!("{nonce}.probe"));
    let ack_path = dir.join(format!("{nonce}.ack"));
    std::fs::write(&probe_path, CAPABILITY_PROBE)?;

    process_native_probes_in(&dir);

    assert!(
        !probe_path.exists(),
        "probe is removed after its ack is published"
    );
    let ack = std::fs::read(&ack_path)?;
    assert!(is_fallback_ack(&ack, CAPABILITY_ACK, nonce));
    assert!(!is_fallback_ack(&ack, CAPABILITY_ACK, "probe-123-46"));

    let blocked_nonce = "probe-999-88";
    let blocked_probe = dir.join(format!("{blocked_nonce}.probe"));
    let blocked_ack = dir.join(format!("{blocked_nonce}.ack"));
    std::fs::write(&blocked_probe, CAPABILITY_PROBE)?;
    std::fs::create_dir(&blocked_ack)?;

    process_native_probes_in(&dir);

    assert!(
        blocked_probe.exists(),
        "a probe stays in place while its acknowledgement cannot be published"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn native_request_is_claimed_until_queue_ack_is_published() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-native-queue-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    std::fs::create_dir_all(&dir)?;
    let nonce = "native-123-45";
    let open_path = dir.join(format!("{nonce}.open"));
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
            b"/tmp/native-\xff.stl".to_vec(),
        ))],
        activation_token: None,
    };
    std::fs::write(&open_path, serialize_request(&request)?)?;

    let mut queued = take_open_requests_in(&dir);
    assert_eq!(queued.len(), 1);
    let Some(delivery) = queued[0].native_delivery.take() else {
        panic!("native requests require a queue acknowledgement");
    };
    assert!(!open_path.exists());
    assert!(delivery.processing_path.exists());
    assert!(!delivery.ack_path.exists());

    let (sender, receiver) = mpsc::channel();
    sender
        .send(queued.remove(0).request)
        .map_err(|_| io::Error::other("test receiver dropped"))?;
    finish_native_delivery(&delivery)?;
    assert_eq!(
        receiver
            .recv()
            .map_err(|_| io::Error::other("test sender dropped"))?
            .paths,
        request.paths
    );
    assert!(!delivery.processing_path.exists());
    let ack = std::fs::read(&delivery.ack_path)?;
    assert!(is_fallback_ack(&ack, OPEN_REQUEST_ACK, nonce));
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn disk_fallback_listener_exits_when_listener_is_dropped() {
    let state_dir =
        std::env::temp_dir().join(format!("occluview-fallback-exit-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&state_dir));
    assert!(std::fs::create_dir_all(&state_dir).is_ok());
    let state_dir_guard = crate::desktop::paths::StateDirGuard::set(&state_dir);

    let (sender, receiver) = mpsc::channel::<OpenRequest>();
    let listener_alive = std::sync::Arc::new(());
    let poller = spawn_disk_fallback_listener(
        sender,
        egui::Context::default(),
        std::sync::Arc::downgrade(&listener_alive),
    );
    drop(receiver);
    drop(listener_alive);

    let (exited_tx, exited_rx) = mpsc::channel();
    let _joiner = thread::spawn(move || {
        drop(exited_tx.send(poller.join()));
    });
    assert!(
        matches!(exited_rx.recv_timeout(Duration::from_secs(5)), Ok(Ok(()))),
        "disk fallback poller did not exit within 5 s of its listener being dropped"
    );
    drop(state_dir_guard);
    drop(std::fs::remove_dir_all(&state_dir));
}

#[cfg(unix)]
#[test]
fn disk_queue_directory_and_files_are_owner_only() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-private-queue-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    publish_new_open_request_in(&dir, b"payload")?;

    let dir_mode = std::fs::metadata(&dir)?.permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700, "the queue directory must be owner-only");
    let entries = std::fs::read_dir(&dir)?
        .filter_map(std::result::Result::ok)
        .collect::<Vec<_>>();
    assert_eq!(entries.len(), 1);
    let file_mode = entries[0].metadata()?.permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o600, "queued request files must be owner-only");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn disk_queue_tightens_a_preexisting_directory_to_owner_only() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-preexisting-queue-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))?;

    publish_new_open_request_in(&dir, b"payload")?;

    assert_eq!(std::fs::metadata(&dir)?.permissions().mode() & 0o777, 0o700);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn disk_queue_rejects_a_symlinked_request_directory() -> Result<()> {
    use std::os::unix::fs::symlink;

    let base = std::env::temp_dir().join(format!(
        "occluview-symlinked-queue-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    let real = base.join("real");
    let link = base.join("link");
    drop(std::fs::remove_dir_all(&base));
    std::fs::create_dir_all(&real)?;
    symlink(&real, &link)?;

    assert!(ensure_private_dir(&link).is_err());
    std::fs::remove_dir_all(base)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn publishing_a_queue_file_does_not_follow_a_symlinked_partial_path() -> Result<()> {
    use std::os::unix::fs::symlink;

    let dir = std::env::temp_dir().join(format!(
        "occluview-symlinked-partial-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"keep")?;
    let target = dir.join("request.open");
    symlink(&victim, target.with_extension("partial"))?;

    let result = publish_request_file(&target, b"payload", write_private_file);

    assert!(
        result.is_err(),
        "a pre-existing partial symlink must not be followed"
    );
    assert_eq!(std::fs::read(&victim)?, b"keep");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn cleanup_removes_stale_auxiliary_queue_files_and_keeps_open_requests() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-orphan-cleanup-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    let stale_modified = SystemTime::now()
        .checked_sub(ORPHAN_FILE_MAX_AGE + Duration::from_secs(1))
        .expect("test clock supports the orphan age");
    for name in [
        "stale.ack",
        "stale.probe",
        "stale.processing",
        "stale.partial",
        "stale.open",
        "fresh.ack",
    ] {
        let path = dir.join(name);
        std::fs::write(&path, b"x")?;
        if name.starts_with("stale") {
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)?
                .set_modified(stale_modified)?;
        }
    }
    let directory = dir.join("directory.ack");
    std::fs::create_dir(&directory)?;

    cleanup_orphaned_native_files(&dir);

    for name in [
        "stale.ack",
        "stale.probe",
        "stale.processing",
        "stale.partial",
    ] {
        assert!(
            !dir.join(name).exists(),
            "{name} is removed after the orphan age"
        );
    }
    assert!(
        dir.join("stale.open").exists(),
        "queued open requests are kept"
    );
    assert!(
        dir.join("fresh.ack").exists(),
        "files younger than the orphan age are kept"
    );
    assert!(directory.exists(), "directories are skipped");
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn valid_request_nonce_accepts_generated_ids_and_rejects_path_characters() {
    assert!(valid_request_nonce(&unique_request_id()));
    assert!(valid_request_nonce("abc-123-XYZ"));
    assert!(valid_request_nonce(&"a".repeat(64)));
    assert!(!valid_request_nonce(""));
    assert!(!valid_request_nonce(".."));
    assert!(!valid_request_nonce("a/b"));
    assert!(!valid_request_nonce("a\\b"));
    assert!(!valid_request_nonce("a.b"));
    assert!(!valid_request_nonce(&"a".repeat(65)));
}

#[test]
fn failed_publish_removes_the_partial_queue_file() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-failed-publish-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir)?;
    let target = dir.join("request.open");
    std::fs::create_dir(&target)?;

    let result = publish_request_file(&target, b"payload", write_private_file);

    assert!(result.is_err(), "publishing over a directory must fail");
    assert!(
        !target.with_extension("partial").exists(),
        "a failed rename removes the partial queue file"
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn audit_tools_122_1_unlink_failure_does_not_redeliver_request() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "occluview-audit-122-{}-{}",
        std::process::id(),
        unique_request_id()
    ));
    drop(std::fs::remove_dir_all(&dir));
    let request = OpenRequest {
        paths: vec![PathBuf::from("/tmp/audit-scan.stl")],
        activation_token: None,
    };
    publish_new_open_request_in(&dir, &serialize_request(&request)?)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500))?;

    let first = take_open_requests_in(&dir);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let second = take_open_requests_in(&dir);

    assert_eq!(
        first.len() + second.len(),
        1,
        "a queued request must be delivered once even when its first removal fails"
    );
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}
