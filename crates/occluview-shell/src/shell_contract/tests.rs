//! Tests that installer and shell registration assets match the supported extensions.

use std::path::PathBuf;

use roxmltree::{Document, Node};

use super::{
    APP_EXE_NAME, DEDICATED_FILE_ICON_EXTENSIONS, OFFERED_ONLY_EXTENSIONS,
    PREVIEW_HANDLER_CATEGORY, SUPPORTED_EXTENSIONS, THUMBNAIL_PROVIDER_CATEGORY, owns_extension,
};

mod lifecycle;
mod open_with;
mod registration;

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
