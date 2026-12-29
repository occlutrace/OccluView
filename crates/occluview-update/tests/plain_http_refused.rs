//! The shipped updater refuses plain-HTTP manifest URLs at the transport, even when
//! tests run the public entry points without the plain-HTTP fixture helpers.

#![allow(
    clippy::expect_used,
    reason = "the integration test unwraps its local loopback listener"
)]

use occluview_update::{UpdateError, check_with};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};

struct PlainHttpProbe {
    listener: TcpListener,
    addr: SocketAddr,
}

impl PlainHttpProbe {
    fn bind() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
        listener
            .set_nonblocking(true)
            .expect("set loopback listener nonblocking");
        let addr = listener.local_addr().expect("local addr");
        Self { listener, addr }
    }

    fn manifest_url(&self) -> String {
        format!("http://{}/latest.json", self.addr)
    }

    /// Whether a client connected before this call. Never waits on a thread or timer.
    fn saw_connection(&self) -> std::io::Result<bool> {
        match self.listener.accept() {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[test]
fn the_shipped_update_agent_refuses_to_reach_a_plain_http_manifest() {
    let probe = PlainHttpProbe::bind();
    let manifest_url = probe.manifest_url();
    let signature_url = format!("{manifest_url}.minisig");

    // Empty key list: the refusal must happen at the transport, not in verification.
    let outcome = check_with(&manifest_url, &signature_url, &[], "0.0.1");

    // `check_with` uses blocking transport, so any connection it opened is
    // already queued on this listener when the call returns.
    assert!(
        !probe
            .saw_connection()
            .expect("poll the loopback listener for a queued connection"),
        "the update agent opened a connection to a plain-HTTP manifest URL. \
         A shipped build must refuse plain HTTP outright, or an https host can \
         redirect the updater onto it and SECURITY.md's promise is broken"
    );
    assert!(
        matches!(outcome, Err(UpdateError::Http(_))),
        "and the refusal must surface as an error rather than a silent None"
    );
}

#[test]
fn the_probe_synchronously_detects_a_queued_connection() {
    let probe = PlainHttpProbe::bind();
    let _client = TcpStream::connect(probe.addr).expect("connect to loopback probe");
    assert!(
        probe
            .saw_connection()
            .expect("poll the loopback listener for a queued connection"),
        "a connection queued before the poll must be visible without waiting"
    );
}
