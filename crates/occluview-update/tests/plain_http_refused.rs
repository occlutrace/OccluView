//! The shipped updater refuses plain-HTTP manifest URLs at the transport. This is an
//! integration test because `download.rs` allows plain HTTP under `cfg(test)`.

#![allow(
    clippy::expect_used,
    reason = "the integration test unwraps its local listener and channels"
)]

use occluview_update::{UpdateError, check_with};
use std::io::Read;
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

fn observing_listener() -> (String, mpsc::Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().expect("local addr").port();
    let (connected_tx, connected_rx) = mpsc::channel();

    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ignored = connected_tx.send(());
            let mut sink = Vec::new();
            drop(stream.read_to_end(&mut sink));
        }
    });

    (format!("http://127.0.0.1:{port}/latest.json"), connected_rx)
}

#[test]
fn the_shipped_update_agent_refuses_to_reach_a_plain_http_manifest() {
    let (manifest_url, connected) = observing_listener();
    let signature_url = format!("{manifest_url}.minisig");

    // Empty key list: the refusal must happen at the transport, not in verification.
    let outcome = check_with(&manifest_url, &signature_url, &[], "0.0.1");

    assert!(
        connected.recv_timeout(Duration::from_millis(750)).is_err(),
        "the update agent opened a connection to a plain-HTTP manifest URL. \
         A shipped build must refuse plain HTTP outright, or an https host can \
         redirect the updater onto it and SECURITY.md's promise is broken"
    );
    assert!(
        matches!(outcome, Err(UpdateError::Http(_))),
        "and the refusal must surface as an error rather than a silent None"
    );
}
