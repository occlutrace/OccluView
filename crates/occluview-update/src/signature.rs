//! Detached minisign signature verification shared by the manifest, artifact, and
//! installer paths. A signature is accepted when any trusted key verifies the
//! message. A key that cannot be parsed is skipped: it authorizes nothing
//! and does not stop another trusted key from verifying.

use minisign_verify::{PublicKey, Signature};

use super::UpdateError;

/// Accept `signature` for `message` when any trusted key verifies it.
///
/// Signatures from older Minisign releases (the legacy scheme) are refused.
///
/// # Errors
///
/// [`UpdateError::BadSignature`] when the signature does not decode or no key
/// verifies it.
pub(super) fn verify_signature(
    pubkeys: &[&str],
    message: &[u8],
    signature: &[u8],
) -> Result<(), UpdateError> {
    let signature_text = std::str::from_utf8(signature).map_err(|_| UpdateError::BadSignature)?;
    let signature =
        Signature::decode(signature_text.trim()).map_err(|_| UpdateError::BadSignature)?;
    for pubkey in pubkeys {
        let Ok(key) = PublicKey::from_base64(pubkey) else {
            continue;
        };
        if key.verify(message, &signature, false).is_ok() {
            return Ok(());
        }
    }
    Err(UpdateError::BadSignature)
}
