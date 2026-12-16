use crate::UpdateError;

/// Every update failure renders an operator sentence that names no crate.
#[test]
fn every_update_error_variant_renders_an_operator_message() {
    let variants = [
        UpdateError::Http("the server returned 503".to_string()),
        UpdateError::BadSignature,
        UpdateError::BadHash,
        UpdateError::ArtifactTooLarge,
        UpdateError::BadManifest("missing version".to_string()),
        UpdateError::NoPlatformAsset,
        UpdateError::Io(std::io::Error::other("the download stopped early")),
        UpdateError::UnsafeDownloadDir("/tmp".to_string()),
        UpdateError::Unsupported,
        UpdateError::UnsupportedInstallerFormat,
    ];
    for variant in &variants {
        let message = variant.to_string();
        assert!(
            !message.trim().is_empty(),
            "empty message for {} ({variant:?})",
            update_error_variant_name(variant)
        );
        assert!(
            !message.contains("occlu-") && !message.contains("occlu_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}

/// Names every variant so a new one cannot be added without a case here.
fn update_error_variant_name(error: &UpdateError) -> &'static str {
    match error {
        UpdateError::Http(_) => "Http",
        UpdateError::BadSignature => "BadSignature",
        UpdateError::BadHash => "BadHash",
        UpdateError::ArtifactTooLarge => "ArtifactTooLarge",
        UpdateError::BadManifest(_) => "BadManifest",
        UpdateError::NoPlatformAsset => "NoPlatformAsset",
        UpdateError::Io(_) => "Io",
        UpdateError::UnsafeDownloadDir(_) => "UnsafeDownloadDir",
        UpdateError::Unsupported => "Unsupported",
        UpdateError::UnsupportedInstallerFormat => "UnsupportedInstallerFormat",
    }
}
