//! Installer lifecycle, smoke scripts, candidate upgrade sequence and CLSID tests.

use roxmltree::Document;

use super::*;

#[test]
fn msi_lifecycle_smoke_lists_every_supported_extension() {
    let source = repo_file("install/test-msi-lifecycle.ps1");

    let supported: Vec<String> = SUPPORTED_EXTENSIONS
        .iter()
        .map(|extension| (*extension).to_owned())
        .collect();
    assert_eq!(
        smoke_script_array(&source, "supportedExtensions"),
        supported,
        "the smoke must check every supported extension"
    );

    let owned: Vec<String> = SUPPORTED_EXTENSIONS
        .iter()
        .filter(|extension| owns_extension(extension))
        .map(|extension| (*extension).to_owned())
        .collect();
    assert_eq!(
        smoke_script_array(&source, "ownedExtensions"),
        owned,
        "the smoke must own exactly the extensions this crate owns"
    );

    let offered: Vec<String> = OFFERED_ONLY_EXTENSIONS
        .iter()
        .map(|extension| (*extension).to_owned())
        .collect();
    assert_eq!(
        smoke_script_array(&source, "offeredOnlyExtensions"),
        offered,
        "the smoke must offer exactly the offered-only extensions"
    );

    let prog_ids = smoke_script_map(&source, "formatProgIds");
    let mut keys: Vec<&str> = prog_ids.iter().map(|(key, _)| key.as_str()).collect();
    keys.sort_unstable();
    let mut expected: Vec<&str> = SUPPORTED_EXTENSIONS.to_vec();
    expected.sort_unstable();
    assert_eq!(
        keys, expected,
        "the smoke formatProgIds map covers every supported extension exactly once"
    );
    for extension in SUPPORTED_EXTENSIONS {
        let prog_id = format!("MeshFile.{}", progid_class(extension));
        let actual = prog_ids
            .iter()
            .find_map(|(key, value)| (key.as_str() == *extension).then_some(value.as_str()));
        assert_eq!(
            actual,
            Some(prog_id.as_str()),
            "the smoke must map {extension} to {prog_id}"
        );
    }

    let friendly_names = smoke_script_map(&source, "formatFriendlyNames");
    for (_, prog_id) in &prog_ids {
        let class = prog_id
            .strip_prefix("MeshFile.")
            .expect("the smoke ProgID names a mesh format");
        let friendly_name = format!("{} File", class.to_ascii_uppercase());
        let actual = friendly_names
            .iter()
            .find_map(|(key, value)| (key == prog_id).then_some(value.as_str()));
        assert_eq!(
            actual,
            Some(friendly_name.as_str()),
            "the smoke must name {prog_id} as {friendly_name}"
        );
    }
}

#[test]
fn shell_smoke_scripts_match_installer_registration_values() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let product_name = wix_variable(&wix, "ProductName").expect("ProductName is defined");
    let shell_clsid = wix_variable(&wix, "ShellClsid").expect("ShellClsid is defined");
    let preview_clsid = wix_variable(&wix, "PreviewClsid").expect("PreviewClsid is defined");
    let thumbnail_category = wix_variable(&wix, "ThumbnailProviderCategory")
        .expect("ThumbnailProviderCategory is defined");
    let preview_category =
        wix_variable(&wix, "PreviewHandlerCategory").expect("PreviewHandlerCategory is defined");
    let prevhost_app_id = wix_variable(&wix, "PrevhostAppId").expect("PrevhostAppId is defined");

    let lifecycle = repo_file("install/test-msi-lifecycle.ps1");
    for expected in [
        format!("$thumbnailCategory = \"{thumbnail_category}\""),
        format!("$previewCategory = \"{preview_category}\""),
        format!("$shellClsid = \"{shell_clsid}\""),
        format!("$previewClsid = \"{preview_clsid}\""),
        format!("$prevhostAppId = \"{prevhost_app_id}\""),
        format!("$productName = \"{product_name}\""),
    ] {
        assert!(
            lifecycle.lines().any(|line| line.trim() == expected),
            "test-msi-lifecycle.ps1 must contain {expected}"
        );
    }

    let preview = repo_file("install/test-preview-handler.ps1");
    assert!(
        preview.contains(&format!("[string]$PreviewClsid = \"{preview_clsid}\"")),
        "test-preview-handler.ps1 must use the installer PreviewClsid"
    );

    let thumbnail = repo_file("install/test-thumbnail-provider.ps1");
    assert!(
        thumbnail
            .lines()
            .any(|line| line.trim() == format!("$thumbnailProviderClsid = \"{shell_clsid}\"")),
        "test-thumbnail-provider.ps1 must use the installer ShellClsid"
    );
}

#[test]
fn private_candidate_downgrade_is_not_blocked_in_the_execute_sequence() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let sequence = wix
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "InstallExecuteSequence")
        .expect("the execute sequence is declared");
    for action in [
        "AppendPrivateVersionCandidate",
        "AcceptPrivateVersionCandidate",
    ] {
        let custom = sequence
            .children()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "Custom"
                    && node.attribute("Action") == Some(action)
            })
            .expect("the candidate property action runs in the execute sequence");
        let condition = custom
            .text()
            .map(str::trim)
            .expect("the candidate property action carries a condition");
        assert!(
            condition.contains("$(var.IsPrivateCandidate)"),
            "{action} must stay limited to the candidate ProductCodes"
        );
        assert!(
            !condition.contains("OCCLUVIEW_PRIVATE_CANDIDATE_ACCEPTED"),
            "{action} must not depend on a UI sequence marker in the execute sequence"
        );
    }
}

#[test]
fn execute_sequence_accepts_the_private_candidate_downgrade() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let sequence = wix
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "InstallExecuteSequence")
        .expect("the execute sequence is declared");
    for (action, expected) in [
        ("AppendPrivateVersionCandidate", "WIX_UPGRADE_DETECTED"),
        ("AcceptPrivateVersionCandidate", "NOT WIX_UPGRADE_DETECTED"),
    ] {
        let custom = sequence
            .children()
            .find(|node| {
                node.is_element()
                    && node.tag_name().name() == "Custom"
                    && node.attribute("Action") == Some(action)
            })
            .expect("the candidate property action runs in the execute sequence");
        let condition = custom
            .text()
            .map(str::trim)
            .expect("the candidate property action carries a condition");
        assert!(
            condition.contains(expected),
            "{action} must carry {expected} in the execute sequence"
        );
    }
}

#[cfg(windows)]
#[test]
fn shell_registration_clsids_match_the_com_server() {
    let wix_source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&wix_source).expect("WiX source is well-formed XML");
    assert_eq!(
        wix_variable(&wix, "ShellClsid").as_deref(),
        Some(crate::com::OCCLUVIEW_THUMBNAIL_CLSID)
    );
    assert_eq!(
        wix_variable(&wix, "PreviewClsid").as_deref(),
        Some(crate::com::OCCLUVIEW_PREVIEW_CLSID)
    );

    let manual = repo_file("install/occluview-shell-registration.reg");
    for clsid in [
        crate::com::OCCLUVIEW_THUMBNAIL_CLSID,
        crate::com::OCCLUVIEW_PREVIEW_CLSID,
    ] {
        assert!(registry_section_exists(
            &manual,
            &format!("HKEY_CLASSES_ROOT\\CLSID\\{clsid}")
        ));
    }
}
