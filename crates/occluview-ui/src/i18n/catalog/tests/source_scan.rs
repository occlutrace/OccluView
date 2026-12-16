//! Pseudo-locale coverage and Rust source key-reference tests.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fluent_bundle::{FluentArgs, FluentValue};
use occluview_i18n::tags::FALLBACK_TAG;

use super::{SOURCES, contract_of, embedded_en_keys, pseudo_catalog};

/// Every English key renders in the pseudo-locale, bracketed and expanded.
#[test]
fn pseudo_locale_covers_every_embedded_key() {
    let (_, source) = SOURCES
        .iter()
        .find(|(tag, _)| *tag == FALLBACK_TAG)
        .expect("en source");
    let contract = contract_of(source).expect("en parses");
    let pseudo = pseudo_catalog().expect("pseudo builds");
    assert!(
        !contract.entries.is_empty(),
        "English catalog must contain messages"
    );
    let mut failures = Vec::new();
    for (key, entry) in &contract.entries {
        let mut format_args = FluentArgs::new();
        for variable in &entry.variables {
            format_args.set(variable.as_str(), FluentValue::from("0"));
        }
        // Multiline selects bracket per variant line; membership proves expansion.
        match pseudo.format(key, Some(&format_args)) {
            Some(rendered) if rendered.contains('⟦') => {}
            other => failures.push(format!("{key}: {other:?}")),
        }
    }
    assert!(failures.is_empty(), "pseudo gaps:\n{}", failures.join("\n"));
}

fn collect_rust_source_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read entry: {error}"))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {}: {error}", path.display()))?;
        if file_type.is_symlink() || path.file_name().is_some_and(|name| name == "target") {
            continue;
        }
        if file_type.is_dir() {
            collect_rust_source_files(&path, files)?;
        } else if file_type.is_file() && path.extension().is_some_and(|extension| extension == "rs")
        {
            files.push(path);
        }
    }
    Ok(())
}

fn unreferenced_english_keys(keys: &BTreeSet<String>, sources: &[String]) -> Vec<String> {
    let sources = sources.join("\n");
    keys.iter()
        .filter(|key| !sources.contains(&format!("\"{key}\"")))
        .cloned()
        .collect()
}

#[test]
fn every_english_key_is_referenced_by_a_tracked_source() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().and_then(Path::parent);
    let workspace_root =
        workspace_root.expect("UI crate should live under the workspace crates directory");
    let mut files = Vec::new();
    let walked = collect_rust_source_files(&workspace_root.join("crates"), &mut files);
    assert!(walked.is_ok(), "source scan failed: {walked:?}");
    assert!(
        files.len() > 100,
        "walked only {} files; the scan is not seeing the workspace",
        files.len()
    );
    let sources: Vec<String> = files
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect();
    let unused = unreferenced_english_keys(&embedded_en_keys(), &sources);
    assert!(
        unused.is_empty(),
        "English catalog keys no source references:\n{}",
        unused.join("\n")
    );
}

#[test]
fn the_unused_key_check_flags_a_key_no_source_names() {
    let keys = BTreeSet::from(["only-in-the-catalog".to_owned()]);
    let sources = vec!["message_id!(\"some-other-key\")".to_owned()];
    assert_eq!(
        unreferenced_english_keys(&keys, &sources),
        vec!["only-in-the-catalog".to_owned()]
    );
}
