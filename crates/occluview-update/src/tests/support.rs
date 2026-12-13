use sha2::{Digest, Sha256};

pub(super) fn test_keypair() -> (minisign::KeyPair, String) {
    let keypair = minisign::KeyPair::generate_unencrypted_keypair().expect("generate test keypair");
    let pubkey = keypair.pk.to_base64();
    (keypair, pubkey)
}

pub(super) fn sign(keypair: &minisign::KeyPair, message: &[u8]) -> String {
    let signature = minisign::sign(None, &keypair.sk, std::io::Cursor::new(message), None, None)
        .expect("sign test payload");
    signature.to_string()
}

/// Serve `body` once over a throwaway local HTTP listener; returns the URL.
pub(super) fn serve_once(body: Vec<u8>, path: &str) -> String {
    use std::io::{Read as _, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test listener");
    let address = listener.local_addr().expect("listener address");
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut discard = [0u8; 4096];
            let _ = stream.read(&mut discard);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    format!("http://{address}{path}")
}

pub(super) fn sha256_hex(payload: &[u8]) -> String {
    Sha256::digest(payload)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
