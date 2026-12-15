use std::os::unix::ffi::{OsStrExt, OsStringExt};

use super::*;

#[test]
fn socket_probe_gets_a_fixed_path_free_ack_without_queueing() {
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut client, server)) = pair else {
        panic!("Unix stream pair setup failed");
    };
    let (sender, receiver) = mpsc::channel();
    let context = egui::Context::default();
    let handler = thread::spawn(move || handle_socket_open_request(server, &sender, &context));

    assert!(client.write_all(&CAPABILITY_PROBE).is_ok());
    assert!(client.shutdown(std::net::Shutdown::Write).is_ok());
    let mut response = [0u8; CAPABILITY_ACK.len()];
    assert!(client.read_exact(&mut response).is_ok());
    assert_eq!(&response, CAPABILITY_ACK);
    assert!(matches!(handler.join(), Ok(Ok(true))));
    assert!(receiver.try_recv().is_err(), "a capability probe queues no paths");
}

#[test]
fn xdg_runtime_dir_ignores_empty_and_relative_values() {
    assert_eq!(xdg_runtime_dir_from(Some(PathBuf::from(""))), None);
    assert_eq!(xdg_runtime_dir_from(Some(PathBuf::from("run/user/1000"))), None);
    assert_eq!(
        xdg_runtime_dir_from(Some(PathBuf::from("/run/user/1000"))),
        Some(PathBuf::from("/run/user/1000"))
    );
}

#[test]
fn native_socket_ack_follows_queue_delivery() {
    let native_path = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/scan-\xff.stl".to_vec()));
    let request = OpenRequest {
        paths: vec![native_path.clone()],
        activation_token: None,
    };
    let payload = serialize_request(&request);
    assert!(payload.is_ok());
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut client, server)) = pair else {
        panic!("Unix stream pair setup failed");
    };
    let (sender, receiver) = mpsc::channel();
    let context = egui::Context::default();
    let handler = thread::spawn(move || handle_socket_open_request(server, &sender, &context));

    assert!(client.write_all(&payload).is_ok());
    assert!(client.shutdown(std::net::Shutdown::Write).is_ok());
    let queued = receiver.recv_timeout(std::time::Duration::from_secs(1));
    assert!(queued.is_ok(), "the request must enter the queue before its ack");
    let Ok(queued) = queued else {
        panic!("native request was not queued");
    };
    assert_eq!(queued.paths[0].as_os_str().as_bytes(), native_path.as_os_str().as_bytes());
    let mut response = [0u8; OPEN_REQUEST_ACK.len()];
    assert!(client.read_exact(&mut response).is_ok());
    assert_eq!(&response, OPEN_REQUEST_ACK);
    assert!(matches!(handler.join(), Ok(Ok(true))));
}

#[test]
fn queued_native_request_repaints_when_disconnected_peer_rejects_ack() {
    let request = OpenRequest {
        paths: vec![PathBuf::from(std::ffi::OsString::from_vec(
            b"/tmp/disconnected-\xff.stl".to_vec(),
        ))],
        activation_token: None,
    };
    let payload = serialize_request(&request);
    assert!(payload.is_ok());
    let Ok(payload) = payload else {
        panic!("required test setup or expected result was missing");
    };
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut client, server)) = pair else {
        panic!("Unix stream pair setup failed");
    };
    let (sender, receiver) = mpsc::channel();
    let repaint_context = egui::Context::default();
    let handler_context = repaint_context.clone();
    let handler = thread::spawn(move || {
        handle_socket_open_request(server, &sender, &handler_context)
    });

    assert!(client.write_all(&payload).is_ok());
    assert!(client.shutdown(std::net::Shutdown::Both).is_ok());
    drop(client);

    let result = handler.join();
    assert!(matches!(result, Ok(Err(_))), "the disconnected peer rejects the ACK");
    let queued = receiver.try_recv();
    assert!(queued.is_ok(), "the accepted request stays queued");
    assert!(repaint_context.has_requested_repaint());
}

#[test]
fn an_unpublished_pid_cannot_create_a_second_primary() {
    let path =
        std::env::temp_dir().join(format!("occluview-unpublished-lock-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let owner = std::fs::OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&path);
    assert!(owner.is_ok());
    let Ok(owner) = owner else {
        panic!("lock setup failed")
    };
    assert!(owner.try_lock().is_ok());
    let contender = acquire_lock_file(path.clone());
    assert!(contender.is_ok());
    let Ok(contender) = contender else {
        panic!("acquisition failed")
    };
    assert!(
        contender.is_secondary(),
        "the primary owns the file before publishing its PID"
    );
    drop(contender);
    drop(owner);
    let _ = std::fs::remove_file(path);
}

#[test]
fn lock_file_contents_cannot_override_kernel_ownership() {
    let path = std::env::temp_dir().join(format!("occluview-lock-pid-{}", std::process::id()));
    for text in ["", "not-a-pid", "0", "42\n"] {
        assert!(std::fs::write(&path, text).is_ok());
        let instance = acquire_lock_file(path.clone());
        assert!(instance.is_ok());
        let Ok(instance) = instance else {
            panic!("acquisition failed")
        };
        assert!(!instance.is_secondary());
        assert_eq!(
            std::fs::read_to_string(&path).ok(),
            Some(format!("{}\n", std::process::id()))
        );
        drop(instance);
    }
    let _ = std::fs::remove_file(path);
}

#[cfg(target_os = "linux")]
#[test]
fn a_current_pid_without_kernel_ownership_does_not_block_startup() {
    let path =
        std::env::temp_dir().join(format!("occluview-current-pid-{}", std::process::id()));
    assert!(std::fs::write(&path, std::process::id().to_string()).is_ok());
    let instance = acquire_lock_file(path.clone());
    assert!(instance.is_ok());
    let Ok(instance) = instance else {
        panic!("acquisition failed")
    };
    assert!(!instance.is_secondary());
    drop(instance);
    let _ = std::fs::remove_file(path);
}

#[cfg(target_os = "linux")]
#[test]
fn stale_lock_file_is_replaced_by_new_primary() {
    let path = std::env::temp_dir()
        .join(format!("occluview-stale-lock-{}", std::process::id()))
        .join(LOCK_FILE_NAME);
    let parent = path.parent().map(Path::to_path_buf);
    assert!(parent.is_some(), "lock path should have parent");
    let Some(parent) = parent else {
        panic!("required test setup or expected result was missing");
    };
    assert!(std::fs::create_dir_all(&parent).is_ok());
    assert!(std::fs::write(&path, u32::MAX.to_string()).is_ok());

    let instance = acquire_lock_file(path.clone());
    assert!(instance.is_ok(), "stale lock should be replaced");
    let Ok(instance) = instance else {
        panic!("required test setup or expected result was missing");
    };

    assert!(!instance.is_secondary());
    assert_eq!(
        std::fs::read_to_string(&path).ok(),
        Some(format!("{}\n", std::process::id()))
    );
    drop(instance);
    assert!(
        path.exists(),
        "keep the stable inode after releasing ownership"
    );
    let restarted = acquire_lock_file(path.clone());
    assert!(restarted.is_ok());
    let Ok(restarted) = restarted else {
        panic!("restart failed")
    };
    assert!(!restarted.is_secondary());
    drop(restarted);
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir(parent);
}

#[cfg(target_os = "linux")]
#[test]
fn live_lock_file_is_treated_as_secondary() {
    let path = std::env::temp_dir()
        .join(format!("occluview-live-lock-{}", std::process::id()))
        .join(LOCK_FILE_NAME);
    let parent = path.parent().map(Path::to_path_buf);
    assert!(parent.is_some(), "lock path should have parent");
    let Some(parent) = parent else {
        panic!("required test setup or expected result was missing");
    };
    assert!(std::fs::create_dir_all(&parent).is_ok());
    let primary = acquire_lock_file(path.clone());
    assert!(primary.is_ok());
    let Ok(primary) = primary else {
        panic!("primary acquisition failed")
    };
    assert!(!primary.is_secondary());

    let instance = acquire_lock_file(path.clone());
    assert!(instance.is_ok(), "live lock should be secondary");
    let Ok(instance) = instance else {
        panic!("required test setup or expected result was missing");
    };

    assert!(instance.is_secondary());
    assert!(path.exists());
    drop(instance);
    drop(primary);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_dir(parent);
}

#[test]
fn listener_socket_and_directory_are_owner_only() {
    let dir = std::env::temp_dir().join(format!(
        "occluview-socket-permissions-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join(SOCKET_NAME);
    let listener = bind_listener_at(&path);
    assert!(listener.is_ok(), "socket bind failed");
    let Ok(_listener) = listener else {
        panic!("socket bind failed");
    };
    let dir_mode = std::fs::metadata(&dir).map(|meta| meta.permissions().mode() & 0o777);
    let socket_mode = std::fs::metadata(&path).map(|meta| meta.permissions().mode() & 0o777);
    assert_eq!(dir_mode.ok(), Some(0o700), "the runtime directory must be owner-only");
    assert_eq!(socket_mode.ok(), Some(0o600), "the socket must be owner-only");
    drop(_listener);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn socket_request_over_the_protocol_limit_is_rejected_without_queueing() {
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut client, server)) = pair else {
        panic!("Unix stream pair setup failed");
    };
    let (sender, receiver) = mpsc::channel();
    let context = egui::Context::default();
    let handler = thread::spawn(move || handle_socket_open_request(server, &sender, &context));

    assert!(client.write_all(&vec![b'x'; MAX_REQUEST_BYTES + 1]).is_ok());
    assert!(client.shutdown(std::net::Shutdown::Write).is_ok());
    assert!(matches!(handler.join(), Ok(Err(_))));
    assert!(receiver.try_recv().is_err(), "an oversized request queues nothing");
}

#[test]
fn bind_listener_replaces_a_stale_socket_path() {
    let dir = std::env::temp_dir().join(format!(
        "occluview-stale-socket-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let path = dir.join(SOCKET_NAME);
    assert!(std::fs::write(&path, b"stale").is_ok());

    let listener = bind_listener_at(&path);
    assert!(listener.is_ok(), "socket bind failed: {listener:?}");
    let Ok(_listener) = listener else {
        panic!("socket bind failed");
    };
    assert!(
        UnixStream::connect(&path).is_ok(),
        "the stale path must become a listening socket"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn socket_request_write_times_out_instead_of_blocking() {
    let base = std::env::temp_dir().join(format!(
        "occluview-socket-write-timeout-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let socket_dir = base.join("occluview");
    assert!(std::fs::create_dir_all(&socket_dir).is_ok());
    let listener = UnixListener::bind(socket_dir.join(SOCKET_NAME));
    assert!(listener.is_ok(), "socket bind failed: {listener:?}");
    let _listener = listener.expect("socket bind failed");
    let previous = std::env::var_os("XDG_RUNTIME_DIR");
    std::env::set_var("XDG_RUNTIME_DIR", &base);

    let request = OpenRequest {
        paths: vec![PathBuf::from("x".repeat(MAX_REQUEST_BYTES - 64))],
        activation_token: None,
    };
    let (sender, receiver) = mpsc::channel();
    let worker = thread::spawn(move || {
        let result = send_socket_open_request(&request);
        let _ = sender.send(result.map_err(|error| error.to_string()));
    });
    let received = receiver.recv_timeout(Duration::from_secs(7));
    match previous {
        Some(value) => std::env::set_var("XDG_RUNTIME_DIR", value),
        None => std::env::remove_var("XDG_RUNTIME_DIR"),
    }
    let result = received.expect("the socket write must return before the timeout");
    let error = result.expect_err("an undrained socket must fail the write");
    assert!(
        error.contains("writing single-instance socket request"),
        "unexpected error: {error}"
    );
    let _ = worker.join();
    drop(_listener);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn legacy_socket_request_is_queued_without_an_ack() {
    let pair = UnixStream::pair();
    assert!(pair.is_ok());
    let Ok((mut client, server)) = pair else {
        panic!("Unix stream pair setup failed");
    };
    let (sender, receiver) = mpsc::channel();
    let context = egui::Context::default();
    let handler = thread::spawn(move || handle_socket_open_request(server, &sender, &context));

    assert!(client.write_all(b"/tmp/a.stl\n/tmp/b.obj\n").is_ok());
    assert!(client.shutdown(std::net::Shutdown::Write).is_ok());
    let queued = receiver.recv_timeout(std::time::Duration::from_secs(1));
    assert!(queued.is_ok(), "the legacy request must be queued");
    let Ok(queued) = queued else {
        panic!("legacy request was not queued");
    };
    assert_eq!(
        queued.paths,
        vec![PathBuf::from("/tmp/a.stl"), PathBuf::from("/tmp/b.obj")]
    );
    let mut response = Vec::new();
    assert!(client.read_to_end(&mut response).is_ok());
    assert!(response.is_empty(), "a legacy request gets no acknowledgment");
    assert!(matches!(handler.join(), Ok(Ok(true))));
}
