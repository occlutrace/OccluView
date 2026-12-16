//! Verifies update payloads against any parseable trusted minisign public key.
//! Unparseable signatures and payloads no trusted key verifies fail as `BadSignature`.

use minisign_verify::{PublicKey, Signature};

use super::UpdateError;

/// Accept `signature` for `message` when any parseable trusted key verifies it.
///
/// # Errors
/// [`UpdateError::BadSignature`] when the signature does not decode or no key verifies it.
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
