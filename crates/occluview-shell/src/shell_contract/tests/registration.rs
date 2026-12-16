//! Installer registry entry and Start menu shortcut tests.

use roxmltree::Document;

use super::open_with::assert_manual_registry_contract;
use super::*;

#[test]
fn explorer_open_with_and_icon_entries_match_the_reader_set() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    assert_eq!(
        wix_variable(&wix, "ThumbnailProviderCategory"),
        Some(THUMBNAIL_PROVIDER_CATEGORY.to_owned())
    );
    assert_eq!(
        wix_variable(&wix, "PreviewHandlerCategory"),
        Some(PREVIEW_HANDLER_CATEGORY.to_owned())
    );
    for (component, file) in [
        ("cmpLicenseFile", "filLicenseFile"),
        ("cmpNoticeFile", "filNoticeFile"),
        ("cmpThirdPartyNotices", "filThirdPartyNotices"),
        ("cmpThirdPartyNoticesNative", "filThirdPartyNoticesNative"),
    ] {
        assert!(wix_element_has_id(&wix, "Component", component));
        assert!(wix_element_has_id(&wix, "File", file));
        assert!(wix_element_has_id(&wix, "ComponentRef", component));
    }
    let removal = wix
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "RemoveExistingProducts")
        .expect("upgrade removal is scheduled");
    assert_eq!(removal.attribute("After"), Some("InstallInitialize"));
    let versions: Vec<_> = wix
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "UpgradeVersion")
        .collect();
    assert!(versions.iter().any(
        |node| node.attribute("Property") == Some("WIX_UPGRADE_DETECTED")
            && node.attribute("IncludeMaximum") == Some("yes")
    ));
    assert!(versions.iter().any(|node| node.attribute("Property")
        == Some("WIX_DOWNGRADE_DETECTED")
        && node.attribute("OnlyDetect") == Some("yes")));

    for extension in SUPPORTED_EXTENSIONS {
        assert_supported_registry_entry(&wix, extension);
    }

    assert!(
        OFFERED_ONLY_EXTENSIONS.is_empty(),
        "every supported extension must be owned by the shell"
    );
    assert!(
        registry_key(
            &wix,
            &format!("Software\\Classes\\Applications\\{APP_EXE_NAME}")
        )
        .is_some(),
        "the Open with executable entry must name the shipped viewer"
    );

    assert_manual_registry_contract(&wix);
}

#[test]
fn start_menu_shortcut_component_keypath_is_machine_wide() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let component = wix
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "Component"
                && node.attribute("Id") == Some("cmpStartMenuShortcut")
        })
        .expect("the Start menu shortcut component is defined");
    let keypath = component
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "RegistryValue"
                && node.attribute("KeyPath") == Some("yes")
        })
        .expect("the Start menu shortcut component declares a registry keypath");
    assert_eq!(
        keypath.attribute("Root"),
        Some("HKLM"),
        "an all-users shortcut must use a per-machine keypath"
    );
}
