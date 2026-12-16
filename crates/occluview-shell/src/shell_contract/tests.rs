//! Tests that installer and shell registration assets match the supported extensions.

use std::collections::BTreeSet;
use std::path::PathBuf;

use roxmltree::{Document, Node};

use super::{
    APP_EXE_NAME, DEDICATED_FILE_ICON_EXTENSIONS, OFFERED_ONLY_EXTENSIONS,
    PREVIEW_HANDLER_CATEGORY, SUPPORTED_EXTENSIONS, THUMBNAIL_PROVIDER_CATEGORY, owns_extension,
};

fn repo_file(path: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).expect("repository contract input is readable")
}

fn registry_key<'a, 'input>(document: &'a Document<'input>, key: &str) -> Option<Node<'a, 'input>> {
    // The package installs perMachine, so every shell key is under HKLM.
    document.descendants().find(|node| {
        node.is_element()
            && node.tag_name().name() == "RegistryKey"
            && node.attribute("Root") == Some("HKLM")
            && node
                .attribute("Key")
                .is_some_and(|value| expand_wix_value(document, value) == key)
    })
}

fn wix_definitions(document: &Document<'_>) -> Vec<(String, String)> {
    document
        .descendants()
        .filter_map(|node| node.pi())
        .filter(|instruction| instruction.target == "define")
        .filter_map(|instruction| instruction.value)
        .filter_map(|definition| definition.split_once('='))
        .map(|(name, value)| {
            (
                name.trim().to_owned(),
                value.trim().trim_matches('"').to_owned(),
            )
        })
        .collect()
}

fn wix_variable(document: &Document<'_>, name: &str) -> Option<String> {
    wix_definitions(document)
        .into_iter()
        .find_map(|(defined_name, value)| (defined_name == name).then_some(value))
}

fn expand_wix_value(document: &Document<'_>, value: &str) -> String {
    let mut expanded = value.to_owned();
    for (name, definition) in wix_definitions(document) {
        expanded = expanded.replace(&format!("$(var.{name})"), &definition);
    }
    expanded
}

fn registry_value(document: &Document<'_>, key: &str, name: Option<&str>) -> Option<String> {
    let key = registry_key(document, key)?;
    key.children()
        .filter(|node| node.is_element() && node.tag_name().name() == "RegistryValue")
        .find(|node| node.attribute("Name") == name)
        .and_then(|node| node.attribute("Value"))
        .map(str::to_owned)
}

fn wix_element_has_id(document: &Document<'_>, element: &str, id: &str) -> bool {
    document.descendants().any(|node| {
        node.is_element() && node.tag_name().name() == element && node.attribute("Id") == Some(id)
    })
}

fn registry_section_exists(registry: &str, key: &str) -> bool {
    let expected = format!("[{key}]");
    registry.lines().map(str::trim).any(|line| line == expected)
}

fn registry_string_value(registry: &str, key: &str, name: &str) -> Option<String> {
    let mut in_section = false;
    for line in registry.lines().map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            in_section = section == key;
            continue;
        }
        if !in_section || line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some((field, value)) = line.split_once('=') else {
            continue;
        };
        if field.trim().trim_matches('"') == name {
            return Some(value.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn progid_class(extension: &str) -> String {
    extension.to_ascii_uppercase()
}

fn smoke_script_array(source: &str, name: &str) -> Vec<String> {
    let opening = format!("${name} = @(");
    let mut lines = source.lines();
    let Some(assignment) = lines.find(|line| line.trim().starts_with(opening.as_str())) else {
        panic!("the smoke must assign ${name} as an array");
    };
    let mut body = assignment
        .trim()
        .strip_prefix(opening.as_str())
        .expect("the array opens on its assignment line")
        .to_owned();
    while !body.trim_end().ends_with(')') {
        let Some(line) = lines.next() else {
            panic!("the smoke array ${name} is closed");
        };
        body.push_str(line.trim());
    }
    body.trim_end_matches(')')
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|value| value.trim().to_owned())
        .collect()
}

fn smoke_script_map(source: &str, name: &str) -> Vec<(String, String)> {
    let opening = format!("${name} = @{{");
    let mut lines = source.lines();
    let Some(_opening_line) = lines.find(|line| line.trim() == opening.as_str()) else {
        panic!("the smoke must assign {name} as a map");
    };
    let mut entries = Vec::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "}" {
            break;
        }
        if !trimmed.is_empty() {
            let (key, value) = trimmed
                .split_once('=')
                .expect("the smoke map entry assigns a value");
            entries.push((
                key.trim().trim_matches('"').to_owned(),
                value.trim().trim_matches('"').to_owned(),
            ));
        }
    }
    entries
}

fn assert_supported_registry_entry(wix: &Document<'_>, extension: &str) {
    assert!(
        occluview_formats::probe::by_extension(extension).is_some(),
        "Explorer must not advertise an extension without a reader: {extension}"
    );
    let shell_ex_entries = [
        (THUMBNAIL_PROVIDER_CATEGORY, "$(var.ShellClsid)"),
        (PREVIEW_HANDLER_CATEGORY, "$(var.PreviewClsid)"),
    ];
    let class = progid_class(extension);
    let progid = format!("MeshFile.{class}");
    let progid_key = format!("Software\\Classes\\{progid}");
    let open_with_key = format!("Software\\Classes\\.{extension}\\OpenWithProgids");
    assert_eq!(
        registry_value(wix, &open_with_key, Some(progid.as_str())).as_deref(),
        Some(""),
        "the MSI Open with entry must resolve to {progid}"
    );
    assert_eq!(
        registry_value(wix, &progid_key, None).as_deref(),
        Some(format!("{class} File").as_str()),
        "the registered file type name must describe {extension}"
    );

    for (category, expected) in shell_ex_entries {
        let key = format!("{progid_key}\\ShellEx\\{category}");
        assert!(registry_key(wix, &key).is_some());
        assert_eq!(registry_value(wix, &key, None).as_deref(), Some(expected));
    }
    let dot_extension_key = format!("Software\\Classes\\.{extension}");
    let owned = owns_extension(extension);
    assert_eq!(
        registry_value(wix, &dot_extension_key, None).as_deref(),
        owned.then_some(progid.as_str()),
        "the extension default names the ProgID only for an owned extension"
    );
    if !owned {
        assert!(registry_key(wix, &format!("{dot_extension_key}\\DefaultIcon")).is_none());
    }
    for (category, expected) in shell_ex_entries {
        let direct = format!("{dot_extension_key}\\ShellEx\\{category}");
        let system =
            format!("Software\\Classes\\SystemFileAssociations\\.{extension}\\ShellEx\\{category}");
        assert_eq!(registry_key(wix, &direct).is_some(), owned);
        assert_eq!(registry_key(wix, &system).is_some(), owned);
        assert_eq!(
            registry_value(wix, &direct, None).as_deref(),
            owned.then_some(expected)
        );
        assert_eq!(
            registry_value(wix, &system, None).as_deref(),
            owned.then_some(expected)
        );
    }

    let edit_key =
        format!("Software\\Classes\\SystemFileAssociations\\.{extension}\\shell\\OccluView.Edit");
    assert!(registry_key(wix, &edit_key).is_some());
    assert!(registry_key(wix, &format!("{edit_key}\\command")).is_some());

    if DEDICATED_FILE_ICON_EXTENSIONS.contains(&extension) {
        let icon_key = format!("{progid_key}\\DefaultIcon");
        assert_eq!(
            registry_value(wix, &icon_key, None).as_deref(),
            Some("[INSTALLFOLDER]occluview-3d.ico")
        );
    }
}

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

fn assert_manual_registry_contract(wix: &Document<'_>) {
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
