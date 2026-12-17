//! Build-time validation of the shared Fluent catalogs and `message_id!` generation
//! for the `occluview-ui` crate.

#![allow(
    clippy::print_stdout,
    reason = "The build script writes cargo directives to stdout."
)]

use std::collections::BTreeSet;
use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use fluent_syntax::ast::Entry;

/// Fluent catalogs owned by `occluview-i18n`, relative to this crate's root.
const CATALOGS: &str = "../occluview-i18n/i18n";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={CATALOGS}");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    check_i18n_key_parity(&manifest_dir)?;
    generate_message_id_macro(&manifest_dir)?;
    Ok(())
}

fn generate_message_id_macro(manifest_dir: &Path) -> Result<(), Box<dyn Error>> {
    let catalog_path = manifest_dir.join(CATALOGS).join("en.ftl");
    let source = fs::read_to_string(&catalog_path)?;
    let resource = fluent_syntax::parser::parse(source.as_str()).map_err(|(_, errors)| {
        let details = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        io::Error::new(
            ErrorKind::InvalidData,
            format!("English Fluent catalog does not parse: {details}"),
        )
    })?;
    let ids = message_ids(resource.body);
    let output_dir = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(output_dir.join("message_ids.rs"), render_macro(&ids))?;
    println!("cargo:rerun-if-changed={}", catalog_path.display());
    Ok(())
}

fn message_ids(entries: Vec<Entry<&str>>) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for entry in entries {
        if let Entry::Message(message) = entry {
            if message.value.is_some() {
                ids.insert(message.id.name.to_owned());
            }
            for attribute in message.attributes {
                ids.insert(format!("{}.{}", message.id.name, attribute.id.name));
            }
        }
    }
    ids
}

fn render_macro(ids: &BTreeSet<String>) -> String {
    let mut arms = ids
        .iter()
        .map(|id| format!("    ({id:?}) => {{ $crate::i18n::MessageId::new({id:?}) }};"))
        .collect::<Vec<_>>();
    arms.push(
        "    ($unknown:literal) => { compile_error!(concat!(\"unknown English Fluent message id: \", $unknown)); };"
            .to_owned(),
    );
    format!(
        "/// Expands to the localized message identifier for a Fluent message key.\n#[macro_export]\nmacro_rules! message_id {{\n{}\n}}\npub use message_id;\n",
        arms.join("\n")
    )
}

// Top-level `key =` lines only; comments, continuations and select syntax never match.
fn check_i18n_key_parity(manifest_dir: &Path) -> Result<(), Box<dyn Error>> {
    let dir = manifest_dir.join(CATALOGS);
    let mut catalogs: Vec<(String, BTreeSet<String>)> = Vec::new();
    let mut entries = fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("ftl") {
            continue;
        }
        let tag = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("unreadable catalog name: {}", path.display()))?
            .to_owned();
        let source = fs::read_to_string(&path)?;
        catalogs.push((tag, ftl_top_level_keys(&source)));
    }
    let baseline = catalogs
        .iter()
        .find(|(tag, _)| tag == "en")
        .ok_or("occluview-i18n/i18n/en.ftl is missing")?;
    if baseline.1.is_empty() {
        return Err("occluview-i18n/i18n/en.ftl carries no keys".into());
    }
    let mut problems = Vec::new();
    for (tag, keys) in &catalogs {
        if tag == "en" {
            continue;
        }
        for key in baseline.1.difference(keys) {
            problems.push(format!("{tag}: missing key '{key}'"));
        }
        for key in keys.difference(&baseline.1) {
            problems.push(format!("{tag}: unused key '{key}'"));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        problems.sort();
        Err(format!(
            "occluview-i18n/i18n catalog key drift vs en (see also the test-time contract):\n{}",
            problems.join("\n")
        )
        .into())
    }
}

fn ftl_top_level_keys(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let head = line.split('=').next()?.trim_end();
            if head.is_empty()
                || head.starts_with('#')
                || head.starts_with(char::is_whitespace)
                || !head
                    .chars()
                    .all(|cell| cell.is_ascii_alphanumeric() || cell == '-' || cell == '_')
            {
                return None;
            }
            Some(head.to_owned())
        })
        .collect()
}
