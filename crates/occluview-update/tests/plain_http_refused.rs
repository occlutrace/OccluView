//! The shipped updater must refuse a plain-HTTP manifest URL, including one
//! reached by an HTTPS redirect. SECURITY.md promises two ordinary HTTPS GETs,
//! but `ureq` follows redirects: an HTTPS host answering with an `http://`
//! Location would be followed, inside the signature boundary but outside the
//! promise made to the reader.
//!
//! This must be an integration test. `src/download.rs` builds the agent with
//! `.https_only(!cfg!(test))`, false only in this crate's unit tests, so a
//! linked copy builds `https_only(true)`, as the shipped binary does.

#![allow(clippy::expect_used)]

use occluview_update::check_with;
use std::io::Read;
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

/// A listener that reports whether anything ever connects to it.
fn observing_listener() -> (String, mpsc::Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().expect("local addr").port();
    let (connected_tx, connected_rx) = mpsc::channel();

    std::thread::spawn(move || {
        // Record a connection if one arrives, then drain the stream, so the
        // test can tell a refusal from a successful fetch.
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = connected_tx.send(());
            let mut sink = Vec::new();
            let _ = stream.read_to_end(&mut sink);
        }
    });

    (format!("http://127.0.0.1:{port}/latest.json"), connected_rx)
}

#[test]
fn the_shipped_update_agent_refuses_to_reach_a_plain_http_manifest() {
    let (manifest_url, connected) = observing_listener();
    let signature_url = format!("{manifest_url}.minisig");

    // The refusal must happen at the transport, before any key or signature is
    // consulted. If plain HTTP were allowed, an empty key list would make the
    // failure one of verification, which is why a connection is what the test
    // looks for.
    let outcome = check_with(&manifest_url, &signature_url, &[], "0.0.1");

    assert!(
        connected.recv_timeout(Duration::from_millis(750)).is_err(),
        "the update agent opened a connection to a plain-HTTP manifest URL. \
         A shipped build must refuse plain HTTP outright, or an https host can \
         redirect the updater onto it and SECURITY.md's promise is broken"
    );
    assert!(
        outcome.is_err(),
        "and the refusal must surface as an error rather than a silent None"
    );
}
