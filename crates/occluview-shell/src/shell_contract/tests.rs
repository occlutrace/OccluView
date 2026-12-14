use super::{
    APP_EXE_NAME, DEDICATED_FILE_ICON_EXTENSIONS, OFFERED_ONLY_EXTENSIONS,
    PREVIEW_HANDLER_CATEGORY, SUPPORTED_EXTENSIONS, THUMBNAIL_PROVIDER_CATEGORY, owns_extension,
};
use roxmltree::{Document, Node};
use std::collections::BTreeSet;
use std::path::PathBuf;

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

fn progid_extension(extension: &str) -> String {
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
    let class = progid_extension(extension);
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

    for category in [THUMBNAIL_PROVIDER_CATEGORY, PREVIEW_HANDLER_CATEGORY] {
        let key = format!("{progid_key}\\ShellEx\\{category}");
        assert!(registry_key(wix, &key).is_some());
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
    for category in [THUMBNAIL_PROVIDER_CATEGORY, PREVIEW_HANDLER_CATEGORY] {
        let direct = format!("{dot_extension_key}\\ShellEx\\{category}");
        let system = format!(
            "Software\\Classes\\SystemFileAssociations\\.{extension}\\ShellEx\\{category}"
        );
        assert_eq!(registry_key(wix, &direct).is_some(), owned);
        assert_eq!(registry_key(wix, &system).is_some(), owned);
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
            owned.then(|| format!("MeshFile.{}", progid_extension(extension)))
        );
        if !owned {
            assert!(!registry_section_exists(
                &manual,
                &format!("{dot_extension}\\DefaultIcon")
            ));
        }
        for category in [THUMBNAIL_PROVIDER_CATEGORY, PREVIEW_HANDLER_CATEGORY] {
            let direct = format!("{dot_extension}\\ShellEx\\{category}");
            let system = format!(
                "HKEY_CLASSES_ROOT\\SystemFileAssociations\\.{extension}\\ShellEx\\{category}"
            );
            assert_eq!(registry_section_exists(&manual, &direct), owned);
            assert_eq!(registry_section_exists(&manual, &system), owned);
        }
    }
}

#[test]
fn open_with_lists_cover_every_supported_extension() {
    let source = repo_file("install/occluview.wxs");
    let wix = Document::parse(&source).expect("WiX source is well-formed XML");
    let manual = repo_file("install/occluview-shell-registration.reg");
    let key = "Software\\Classes\\Applications\\occluview.exe\\SupportedTypes";
    let manual_key = "HKEY_CLASSES_ROOT\\Applications\\occluview.exe\\SupportedTypes";
    for extension in SUPPORTED_EXTENSIONS {
        let name = format!(".{extension}");
        assert_eq!(
            registry_value(&wix, key, Some(name.as_str())).as_deref(),
            Some(""),
            "the MSI Open with list offers {name}"
        );
        assert_eq!(
            registry_string_value(&manual, manual_key, name.as_str()).as_deref(),
            Some(""),
            "the manual registration Open with list offers {name}"
        );
    }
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
        .map(|class| class.to_ascii_lowercase())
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
    for extension in SUPPORTED_EXTENSIONS {
        let prog_id = format!("MeshFile.{}", progid_extension(extension));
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
    for (prog_id, _) in &prog_ids {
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

fn wix_variable(document: &Document<'_>, name: &str) -> Option<String> {
    wix_definitions(document)
        .into_iter()
        .find_map(|(defined_name, value)| (defined_name == name).then_some(value))
}

#[test]
fn linux_mime_metadata_preserves_supported_types() {
    let source = repo_file("install/linux/occluview-mime.xml");
    let mime = Document::parse(&source).expect("shared MIME metadata is well-formed XML");
    let wavefront = mime
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "mime-type"
                && node.attribute("type") == Some("model/obj")
        })
        .expect("the Wavefront MIME type is declared");
    for pattern in ["*.obj", "*.OBJ"] {
        assert!(wavefront.children().any(|node| {
            node.is_element()
                && node.tag_name().name() == "glob"
                && node.attribute("pattern") == Some(pattern)
                && node.attribute("weight") == Some("60")
        }));
    }

    let ply = mime
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "mime-type"
                && node.attribute("type") == Some("application/x-ply")
        })
        .expect("the PLY MIME type is declared");
    for pattern in ["*.ply", "*.PLY"] {
        assert!(ply.children().any(|node| {
            node.is_element()
                && node.tag_name().name() == "glob"
                && node.attribute("pattern") == Some(pattern)
        }));
    }

    let off = mime
        .descendants()
        .find(|node| {
            node.is_element()
                && node.tag_name().name() == "mime-type"
                && node.attribute("type") == Some("application/x-off")
        })
        .expect("the OFF MIME type is declared");
    for pattern in ["*.off", "*.OFF"] {
        assert!(off.children().any(|node| {
            node.is_element()
                && node.tag_name().name() == "glob"
                && node.attribute("pattern") == Some(pattern)
        }));
    }
}

#[cfg(target_os = "linux")]
#[expect(
    clippy::too_many_lines,
    reason = "the fixture builds a complete package tree before one checker run"
)]
#[test]
fn check_deb_reports_missing_readme() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    fn write_file(path: &std::path::Path, contents: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("fixture directory");
        }
        std::fs::write(path, contents).expect("fixture file");
    }

    fn make_executable(path: &std::path::Path) {
        let mut permissions = std::fs::metadata(path)
            .expect("fixture metadata")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions).expect("fixture permissions");
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let pid = std::process::id();
    let work = std::env::temp_dir().join(format!("occluview-check-deb-{pid}-{stamp}"));
    let package = work.join("package");
    let control = package.join("DEBIAN");

    write_file(
        &control.join("control"),
        "Package: occluview\n\
         Version: 1.2.3\n\
         Architecture: amd64\n\
         Maintainer: Dental Cloud Technologies <dev@occlutrace.ai>\n\
         Depends: libegl1, libstdc++6, libxkbcommon-x11-0\n\
         Recommends: xdg-desktop-portal, libnotify-bin\n\
         Description: OccluView package fixture\n",
    );
    for script in ["postinst", "postrm"] {
        let path = control.join(script);
        write_file(
            &path,
            "#!/bin/sh\n\
             update-desktop-database || true\n\
             update-mime-database /usr/share/mime || true\n\
             gtk-update-icon-cache /usr/share/icons/hicolor || true\n",
        );
        make_executable(&path);
    }
    for binary in ["occluview", "occluview-cli"] {
        let path = package.join("usr/bin").join(binary);
        write_file(&path, "#!/bin/sh\nexit 0\n");
        make_executable(&path);
    }
    for path in [
        "usr/share/applications/ai.occlutrace.OccluView.desktop",
        "usr/share/metainfo/ai.occlutrace.OccluView.metainfo.xml",
        "usr/share/mime/packages/occluview-mime.xml",
        "usr/share/thumbnailers/ai.occlutrace.OccluView.thumbnailer",
    ] {
        write_file(&package.join(path), "fixture\n");
    }
    for size in [16, 22, 24, 32, 48, 64, 128, 256, 512] {
        write_file(
            &package.join(format!("usr/share/icons/hicolor/{size}x{size}/apps/occluview.png")),
            "fixture\n",
        );
    }
    for icon in [
        "model-stl.svg",
        "model-obj.svg",
        "model-gltf-binary.svg",
        "application-x-ply.svg",
        "application-x-off.svg",
    ] {
        write_file(
            &package.join(format!("usr/share/icons/hicolor/scalable/mimetypes/{icon}")),
            "<svg/>\n",
        );
    }

    let deb = work.join("fixture.deb");
    let build = Command::new("dpkg-deb")
        .arg("--build")
        .arg(&package)
        .arg(&deb)
        .output()
        .expect("dpkg-deb is installed");
    let build_stderr = String::from_utf8_lossy(&build.stderr);
    assert!(
        build.status.success(),
        "the fixture package builds: {build_stderr}"
    );

    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let check = Command::new("bash")
        .arg(repo.join("install/linux/check-deb.sh"))
        .arg(&deb)
        .current_dir(&repo)
        .output()
        .expect("bash is installed");
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert_eq!(
        check.status.code(),
        Some(1),
        "the checker rejects a package without the README: {stderr}"
    );
    assert_eq!(
        stderr.trim_end(),
        "missing package path: usr/share/doc/occluview/README.md",
        "the checker reaches the README check instead of misreading its own call"
    );
    assert!(
        !stderr.contains("missing package path: require_path"),
        "the checker must not pass its own function name as a package path"
    );

    std::fs::remove_dir_all(&work).expect("fixture cleanup");
}

#[test]
fn ci_macos_launch_services_assigns_sample_inputs() {
    let workflow: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(&repo_file(".github/workflows/manual-verification.yml"))
            .expect("the manual verification workflow is well-formed YAML");
    let steps = workflow["jobs"]["macos-arm"]["steps"]
        .as_sequence()
        .expect("the macOS job lists steps");
    let run = steps
        .iter()
        .find(|step| {
            step["name"].as_str() == Some("Install package and open a mesh through LaunchServices")
        })
        .and_then(|step| step["run"].as_str())
        .expect("the LaunchServices step runs a script");

    let lines = run.lines().map(str::trim).collect::<Vec<_>>();
    let sample_assignment = lines
        .iter()
        .position(|line| line.starts_with("sample="))
        .expect("the step assigns the sample input");
    let warm_assignment = lines
        .iter()
        .position(|line| line.starts_with("warm_sample="))
        .expect("the step assigns the warm sample input");
    let first_use = lines
        .iter()
        .position(|line| line.contains("$sample"))
        .expect("the step uses the sample input");
    assert!(
        sample_assignment < first_use,
        "the sample input is assigned before its first use"
    );
    assert!(
        warm_assignment < first_use,
        "the warm sample input is assigned before the first sample use"
    );

    let sample = lines[sample_assignment]
        .strip_prefix("sample=")
        .map(|value| value.trim_matches('"'))
        .expect("the sample assignment is a quoted path");
    assert_eq!(sample, "fuzz/seeds/stl/one_triangle_ascii.stl");
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sample_path = repo.join(sample);
    let sample_bytes = std::fs::read(&sample_path)
        .unwrap_or_else(|error| panic!("the sample mesh is readable: {error}"));
    assert!(!sample_bytes.is_empty(), "the sample mesh is non-empty");

    let warm_sample = lines[warm_assignment]
        .strip_prefix("warm_sample=")
        .map(|value| value.trim_matches('"'))
        .expect("the warm sample assignment is a quoted path");
    assert!(warm_sample.ends_with(".stl"));
}

#[test]
fn workspace_repository_is_the_public_repository() {
    assert_eq!(
        env!("CARGO_PKG_REPOSITORY"),
        "https://github.com/occlutrace/OccluView"
    );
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

#[test]
fn workflow_secrets_and_tokens_stay_in_their_steps() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut workflows = std::fs::read_dir(&root)
        .expect("the workflow directory is readable")
        .map(|entry| entry.expect("the workflow entry is readable").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yml"))
        .collect::<Vec<_>>();
    workflows.sort();
    assert!(!workflows.is_empty(), "the repository has workflow files");

    for path in workflows {
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("workflow file names are UTF-8");
        let source = std::fs::read_to_string(&path).expect("the workflow is readable");
        let workflow: serde_yaml_ng::Value =
            serde_yaml_ng::from_str(&source).expect("the workflow is well-formed YAML");

        assert_environment_is_free(&workflow["env"], file, "top level");
        for (name, job) in workflow["jobs"].as_mapping().into_iter().flatten() {
            let name = name.as_str().expect("job names are strings");
            assert_environment_is_free(&job["env"], file, name);
            for step in job["steps"].as_sequence().into_iter().flatten() {
                let Some(run) = step["run"].as_str() else {
                    continue;
                };
                let Some(decode) = run.find("base64 --decode") else {
                    continue;
                };
                let umask = run.find("umask 077");
                assert!(
                    umask.is_some_and(|umask| umask < decode),
                    "{file}: a {name} step decodes data before setting umask 077"
                );
            }
        }
    }
}

fn assert_environment_is_free(env: &serde_yaml_ng::Value, file: &str, scope: &str) {
    for (key, value) in env.as_mapping().into_iter().flatten() {
        let key = key.as_str().unwrap_or("<non-string>");
        let value = value.as_str().unwrap_or_default();
        assert!(
            !value.contains("secrets.") && !value.contains("github.token"),
            "{file}: the {scope} environment must not carry {key}"
        );
    }
}
