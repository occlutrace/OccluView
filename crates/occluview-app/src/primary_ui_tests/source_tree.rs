//! Repository contracts over workspace sources: no machine paths, no case numbers.

use super::*;
use std::path::Path;

/// Home names used by fixtures; any other is a private path.
const FIXTURE_HOME_NAMES: &[&str] = &["clinic", "me", "operator", "user"];

const HOME_PREFIXES: &[&str] = &["/home/", "/Users/", "C:\\Users\\", "C:\\\\Users\\\\"];

/// Shortest digit run that reads as a case number, not a version or count.
const MIN_CASE_NUMBER_DIGITS: usize = 5;

fn segment_after(text: &str, offset: usize, prefix: &str) -> Option<String> {
    let rest = text.get(offset + prefix.len()..)?;
    let segment: String = rest
        .chars()
        .take_while(|character| {
            character.is_alphanumeric()
                || *character == '_'
                || *character == '-'
                || *character == '.'
        })
        .collect();
    (!segment.is_empty()).then_some(segment)
}

/// A `/tmp` segment with a dash and a digit, like a tool scratch directory.
fn looks_like_a_session_scratchpad(segment: &str) -> bool {
    segment.contains('-') && segment.chars().any(|character| character.is_ascii_digit())
}

fn case_numbers_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (offset, _) in text.match_indices('#') {
        let digits: String = text
            .get(offset + 1..)
            .unwrap_or_default()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.len() >= MIN_CASE_NUMBER_DIGITS {
            found.push(format!("#{digits}"));
        }
    }
    found
}

/// Private paths and case numbers in `text` or the file name, as `path: token`.
fn privacy_offenders(path: &Path, text: &str) -> Vec<String> {
    let mut offenders = Vec::new();
    for &prefix in HOME_PREFIXES {
        for (offset, _) in text.match_indices(prefix) {
            let Some(segment) = segment_after(text, offset, prefix) else {
                continue;
            };
            if !FIXTURE_HOME_NAMES.contains(&segment.as_str()) {
                offenders.push(format!("{}: {prefix}{segment}", path.display()));
            }
        }
    }
    for (offset, _) in text.match_indices("/tmp/") {
        let Some(segment) = segment_after(text, offset, "/tmp/") else {
            continue;
        };
        if looks_like_a_session_scratchpad(&segment) {
            offenders.push(format!("{}: /tmp/{segment}", path.display()));
        }
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    for case_number in case_numbers_in(text)
        .into_iter()
        .chain(case_numbers_in(file_name))
    {
        offenders.push(format!("{}: {case_number}", path.display()));
    }
    offenders
}

/// The guard's own file, which the workspace walk skips.
fn is_guard_source(path: &Path) -> bool {
    path.ends_with("primary_ui_tests/source_tree.rs")
}

#[test]
fn no_source_file_carries_a_private_path_or_a_patient_identifier() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().and_then(Path::parent);
    assert!(
        workspace_root.is_some(),
        "app crate should live under the workspace crates directory"
    );
    let Some(workspace_root) = workspace_root else {
        return;
    };
    let mut source_files = Vec::new();
    let collected = collect_rust_source_files(&workspace_root.join("crates"), &mut source_files);
    assert!(collected.is_ok(), "source scan failed: {collected:?}");
    assert!(
        source_files.len() > 100,
        "walked only {} files; the scan is not seeing the workspace",
        source_files.len()
    );

    let mut offenders = Vec::new();
    for path in source_files {
        if is_guard_source(&path) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        offenders.extend(privacy_offenders(&path, &text));
    }

    assert!(
        offenders.is_empty(),
        "tracked sources must not carry an absolute machine path, a tool \
         session scratch path, or a patient case number:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn the_privacy_guard_flags_planted_paths_and_case_numbers() {
    let root = std::env::temp_dir().join(format!("occluview-privacy-{}", std::process::id()));
    let outcome = (|| -> Result<(), String> {
        std::fs::create_dir_all(&root)
            .map_err(|error| format!("cannot create fixture directory: {error}"))?;
        let write = |name: &str, body: &str| -> Result<(), String> {
            std::fs::write(root.join(name), body)
                .map_err(|error| format!("cannot write fixture: {error}"))
        };
        write(
            "machine.rs",
            "const ROOT: &str = \"/home/zer0ltrnce/occluview\";\n",
        )?;
        write(
            "scratch.rs",
            "const OUT: &str = \"/tmp/nerfio-1101/overlay.png\";\n",
        )?;
        write(
            "patient.rs",
            "const SCAN: &str = \"upper_jaw_pretreatment_#148438659.stl\";\n",
        )?;
        write(
            "clean.rs",
            "const TMP: &str = \"/tmp/a.stl\";\nconst HOME: &str = \"/home/user\";\n",
        )?;
        Ok(())
    })();
    assert!(outcome.is_ok(), "fixture setup failed: {outcome:?}");

    let mut files = Vec::new();
    let collected = collect_rust_source_files(&root, &mut files);
    assert!(collected.is_ok(), "fixture walk failed: {collected:?}");

    let mut flagged = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        flagged.extend(privacy_offenders(path, &text));
    }
    let _ = std::fs::remove_dir_all(&root);

    let count_for = |name: &str| flagged.iter().filter(|line| line.contains(name)).count();
    assert_eq!(
        count_for("machine.rs"),
        1,
        "a planted absolute machine path must be flagged: {flagged:?}"
    );
    assert_eq!(
        count_for("scratch.rs"),
        1,
        "a planted tool-session scratch path must be flagged: {flagged:?}"
    );
    assert_eq!(
        count_for("patient.rs"),
        1,
        "a planted case number must be flagged: {flagged:?}"
    );
    assert_eq!(
        count_for("clean.rs"),
        0,
        "fixture-shaped paths must not be flagged: {flagged:?}"
    );
}
