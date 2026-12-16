//! Manual registry contract, Open with list, extension ownership and icon list tests.

use std::collections::BTreeSet;

use roxmltree::Document;

use super::*;

pub(super) fn assert_manual_registry_contract(wix: &Document<'_>) {
    let manual = repo_file("install/occluview-shell-registration.reg");
    let preview_app_id = "{6D2B5079-2F0B-48DD-AB7F-97CEC514D30B}";
    let shell_clsid = wix_variable(wix, "ShellClsid").expect("the shell CLSID is defined");
    let preview_clsid = wix_variable(wix, "PreviewClsid").expect("the preview CLSID is defined");
    assert_eq!(
        wix_variable(wix, "PrevhostAppId").as_deref(),
        Some(preview_app_id)
    );
    assert_eq!(
        registry_string_value(
            &manual,
            "HKEY_CLASSES_ROOT\\CLSID\\{9F3A1B2C-4D5E-4F60-8A7B-9C0D1E2F3046}",
            "AppID"
        )
        .as_deref(),
        Some(preview_app_id),
        "manual shell registration uses Windows' Prevhost AppID"
    );
    assert!(!registry_section_exists(
        &manual,
        &format!("HKEY_CLASSES_ROOT\\AppID\\{preview_app_id}")
    ));
    for extension in SUPPORTED_EXTENSIONS {
        let dot_extension = format!("HKEY_CLASSES_ROOT\\.{extension}");
        let owned = owns_extension(extension);
        assert_eq!(
            registry_string_value(&manual, &dot_extension, "@"),
            owned.then(|| format!("MeshFile.{}", progid_class(extension)))
        );
        if !owned {
            assert!(!registry_section_exists(
                &manual,
                &format!("{dot_extension}\\DefaultIcon")
            ));
        }
        for (category, expected) in [
            (THUMBNAIL_PROVIDER_CATEGORY, shell_clsid.as_str()),
            (PREVIEW_HANDLER_CATEGORY, preview_clsid.as_str()),
        ] {
            let direct = format!("{dot_extension}\\ShellEx\\{category}");
            let system = format!(
                "HKEY_CLASSES_ROOT\\SystemFileAssociations\\.{extension}\\ShellEx\\{category}"
            );
            assert_eq!(registry_section_exists(&manual, &direct), owned);
            assert_eq!(registry_section_exists(&manual, &system), owned);
            assert_eq!(
                registry_string_value(&manual, &direct, "@").as_deref(),
                owned.then_some(expected)
            );
            assert_eq!(
                registry_string_value(&manual, &system, "@").as_deref(),
                owned.then_some(expected)
            );
        }
    }
}

#[test]
fn open_with_lists_cover_every_supported_extension() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let manual = repo_file("install/occluview-shell-registration.reg");
    let key = format!("Software\\Classes\\Applications\\{APP_EXE_NAME}\\SupportedTypes");
    let manual_key = format!("HKEY_CLASSES_ROOT\\Applications\\{APP_EXE_NAME}\\SupportedTypes");
    for extension in SUPPORTED_EXTENSIONS {
        let name = format!(".{extension}");
        assert_eq!(
            registry_value(&wix, &key, Some(name.as_str())).as_deref(),
            Some(""),
            "the MSI Open with list offers {name}"
        );
        assert_eq!(
            registry_string_value(&manual, &manual_key, name.as_str()).as_deref(),
            Some(""),
            "the manual registration Open with list offers {name}"
        );
    }
}

#[test]
fn owns_extension_accepts_only_lowercase_supported_extensions() {
    assert!(owns_extension("stl"));
    assert!(!owns_extension("STL"));
    assert!(!owns_extension(".stl"));
    assert!(!owns_extension(""));
}

/// The installer's icon entries and this crate's declared list are
/// independent, so the test detects drift between them.
#[test]
fn the_shipped_icon_entries_match_the_declared_icon_list() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let shipped: BTreeSet<String> = wix
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "RegistryKey")
        .filter_map(|node| node.attribute("Key"))
        .filter_map(|key| key.strip_prefix("Software\\Classes\\MeshFile."))
        .filter_map(|class| class.strip_suffix("\\DefaultIcon"))
        .map(str::to_ascii_lowercase)
        .collect();
    let declared: BTreeSet<String> = DEDICATED_FILE_ICON_EXTENSIONS
        .iter()
        .map(|extension| (*extension).to_owned())
        .collect();
    assert_eq!(
        declared.len(),
        DEDICATED_FILE_ICON_EXTENSIONS.len(),
        "the declared icon list repeats an extension"
    );
    assert_eq!(
        shipped, declared,
        "the installer ships a DefaultIcon for exactly the declared extensions"
    );
}
