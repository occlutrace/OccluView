use std::fs;
use std::path::Path;

use serde_json::json;
use sha2::{Digest, Sha256};

use super::case::CaseResult;

pub(super) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(*byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(*byte & 0x0f)]));
    }
    encoded
}

fn update_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

/// Case ID, corpus-relative path, and file SHA-256, in that order.
pub(super) type SourceRecord = (String, String, [u8; 32]);

/// Receipt digest over the manifest hash and each source record, in manifest order.
/// `scripts/write-private-acceptance-receipt.py` rebuilds it from the same domain
/// tag, field order and length prefixes, so both encodings must stay identical.
pub(super) fn corpus_digest(manifest_sha: &[u8; 32], entries: &[SourceRecord]) -> String {
    let mut hasher = Sha256::new();
    update_field(&mut hasher, b"occluview-private-acceptance-corpus-v1");
    update_field(&mut hasher, manifest_sha);
    for (case_id, private_relative_path, file_sha) in entries {
        update_field(&mut hasher, case_id.as_bytes());
        update_field(&mut hasher, private_relative_path.as_bytes());
        update_field(&mut hasher, file_sha);
    }
    hex_digest(&hasher.finalize())
}

/// Receipt document with the manifest digest, optional corpus digest, pass flag and case rows.
pub(super) fn receipt_document(
    manifest_sha: &[u8; 32],
    corpus_sha: Option<&str>,
    all_passed: bool,
    cases: &[CaseResult],
) -> serde_json::Value {
    json!({
        "schema_version": 1,
        "manifest_sha256": hex_digest(manifest_sha),
        "corpus_sha256": corpus_sha,
        "all_passed": all_passed,
        "cases": cases,
    })
}

/// Write the progress receipt after one case: no corpus digest and `all_passed` false.
pub(super) fn write_progress(path: &Path, manifest_sha: &[u8; 32], cases: &[CaseResult]) {
    let document = receipt_document(manifest_sha, None, false, cases);
    let bytes = serde_json::to_vec_pretty(&document).expect("acceptance results serialize");
    fs::write(path, bytes).expect("acceptance progress writes");
}
