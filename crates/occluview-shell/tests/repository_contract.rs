//! Repository contract tests.
#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

#[cfg(target_os = "linux")]
use std::process::Command;

use roxmltree::Document;

fn repo_file(path: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).expect("repository contract input is readable")
}

#[cfg(target_os = "linux")]
const DEB_CONTROL: &str = "Package: occluview\n\
     Version: 1.2.3\n\
     Architecture: amd64\n\
     Maintainer: Dental Cloud Technologies <dev@occlutrace.ai>\n\
     Depends: libegl1, libstdc++6, libxkbcommon-x11-0\n\
     Recommends: xdg-desktop-portal, libnotify-bin\n\
     Description: OccluView package fixture\n";

#[cfg(target_os = "linux")]
fn write_file(path: &std::path::Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("fixture directory");
    }
    std::fs::write(path, contents).expect("fixture file");
}

#[cfg(target_os = "linux")]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;

    let mut permissions = std::fs::metadata(path)
        .expect("fixture metadata")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).expect("fixture permissions");
}

#[cfg(target_os = "linux")]
fn check_deb_work_dir(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let pid = std::process::id();
    std::env::temp_dir().join(format!("occluview-check-deb-{name}-{pid}-{stamp}"))
}

#[cfg(target_os = "linux")]
fn write_deb_fixture(package: &std::path::Path, control_contents: &str) {
    let control = package.join("DEBIAN");

    write_file(&control.join("control"), control_contents);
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
}

#[cfg(target_os = "linux")]
fn build_fixture_deb(package: &std::path::Path, deb: &std::path::Path) {
    let build = Command::new("dpkg-deb")
        .arg("--build")
        .arg(package)
        .arg(deb)
        .output()
        .expect("dpkg-deb is installed");
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(
        build.status.success(),
        "the fixture package builds: {stderr}"
    );
}

#[cfg(target_os = "linux")]
fn run_check_deb(deb: &std::path::Path) -> std::process::Output {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    Command::new("bash")
        .arg(repo.join("install/linux/check-deb.sh"))
        .arg(deb)
        .current_dir(&repo)
        .output()
        .expect("bash is installed")
}

#[cfg(target_os = "linux")]
#[test]
fn check_deb_reports_missing_readme() {
    let work = check_deb_work_dir("missing-readme");
    let package = work.join("package");

    write_deb_fixture(&package, DEB_CONTROL);

    let deb = work.join("fixture.deb");
    build_fixture_deb(&package, &deb);

    let check = run_check_deb(&deb);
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

#[cfg(target_os = "linux")]
#[test]
fn check_deb_rejects_directory_payload_entry() {
    let work = check_deb_work_dir("directory-entry");
    let package = work.join("package");

    write_deb_fixture(&package, DEB_CONTROL);
    std::fs::create_dir_all(package.join("usr/share/doc/occluview/README.md"))
        .expect("fixture directory entry");

    let deb = work.join("fixture.deb");
    build_fixture_deb(&package, &deb);

    let check = run_check_deb(&deb);
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert_eq!(
        check.status.code(),
        Some(1),
        "the checker rejects a directory payload entry: {stderr}"
    );
    assert!(
        stderr
            .trim_end()
            .ends_with("missing package path: usr/share/doc/occluview/README.md"),
        "the checker reports the directory as a missing file: {stderr}"
    );

    std::fs::remove_dir_all(&work).expect("fixture cleanup");
}

#[cfg(target_os = "linux")]
#[test]
fn check_deb_rejects_symlink_payload_entry() {
    let work = check_deb_work_dir("symlink-entry");
    let package = work.join("package");

    write_deb_fixture(&package, DEB_CONTROL);
    std::fs::create_dir_all(package.join("usr/share/doc/occluview")).expect("fixture directory");
    std::os::unix::fs::symlink("/etc/hosts", package.join("usr/share/doc/occluview/README.md"))
        .expect("fixture symlink");

    let deb = work.join("fixture.deb");
    build_fixture_deb(&package, &deb);

    let check = run_check_deb(&deb);
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert_eq!(
        check.status.code(),
        Some(1),
        "the checker rejects a symlink payload entry: {stderr}"
    );
    assert!(
        stderr
            .trim_end()
            .ends_with("missing package path: usr/share/doc/occluview/README.md"),
        "the checker reports the symlink as a missing file: {stderr}"
    );

    std::fs::remove_dir_all(&work).expect("fixture cleanup");
}

#[cfg(target_os = "linux")]
#[test]
fn check_deb_rejects_substring_control_fields() {
    let work = check_deb_work_dir("substring-control");
    let package = work.join("package");

    let control = DEB_CONTROL.replacen("Package: occluview", "Package: occluview-impostor", 1);
    write_deb_fixture(&package, &control);

    let deb = work.join("fixture.deb");
    build_fixture_deb(&package, &deb);

    let check = run_check_deb(&deb);
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert_eq!(
        check.status.code(),
        Some(1),
        "the checker rejects a substring Package field: {stderr}"
    );
    assert!(
        !stderr.contains("missing package path"),
        "the checker must stop at the control field: {stderr}"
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
    let warm_first_use = lines
        .iter()
        .position(|line| line.contains("$warm_sample"))
        .expect("the step uses the warm sample input");
    assert!(
        warm_assignment < warm_first_use,
        "the warm sample input is assigned before its first use"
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
fn workflow_secrets_and_tokens_stay_in_their_steps() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut workflows = std::fs::read_dir(&root)
        .expect("the workflow directory is readable")
        .map(|entry| entry.expect("the workflow entry is readable").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yml" || extension == "yaml")
        })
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

#[test]
fn workspace_repository_is_the_public_repository() {
    assert_eq!(
        env!("CARGO_PKG_REPOSITORY"),
        "https://github.com/occlutrace/OccluView"
    );
}
