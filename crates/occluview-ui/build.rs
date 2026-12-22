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
use std::path::{Path, PathBuf};

use fluent_syntax::ast::Entry;

/// Fluent catalogs owned by `occluview-i18n`, relative to this crate's root.
const CATALOGS: &str = "../occluview-i18n/i18n";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={CATALOGS}");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let catalog_dir = manifest_dir.join(CATALOGS);
    let catalogs = read_catalogs(&catalog_dir)?;
    let english = english_keys(&catalogs)?;
    check_i18n_key_parity(&catalogs, english)?;
    generate_message_id_macro(&catalog_dir, english)?;
    Ok(())
}

/// One catalog's tag with its message and attribute keys.
type Catalog = (String, BTreeSet<String>);

/// Read every `.ftl` catalog in `dir`, sorted by tag, with its message and attribute keys.
fn read_catalogs(dir: &Path) -> Result<Vec<Catalog>, Box<dyn Error>> {
    let mut entries = fs::read_dir(dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut catalogs = Vec::new();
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
        let keys = catalog_keys(&tag, source.as_str())?;
        catalogs.push((tag, keys));
    }
    Ok(catalogs)
}

/// Parse one catalog and return its message ids and `id.attribute` ids.
fn catalog_keys(tag: &str, source: &str) -> Result<BTreeSet<String>, Box<dyn Error>> {
    let resource = fluent_syntax::parser::parse(source).map_err(|(_, errors)| {
        let details = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        format!("Fluent catalog {tag}.ftl does not parse: {details}")
    })?;
    Ok(message_ids(resource.body))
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

fn english_keys(
    catalogs: &[(String, BTreeSet<String>)],
) -> Result<&BTreeSet<String>, Box<dyn Error>> {
    let (_, keys) = catalogs
        .iter()
        .find(|(tag, _)| tag == "en")
        .ok_or("occluview-i18n/i18n/en.ftl is missing")?;
    Ok(keys)
}

fn generate_message_id_macro(
    catalog_dir: &Path,
    ids: &BTreeSet<String>,
) -> Result<(), Box<dyn Error>> {
    let output_dir = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(output_dir.join("message_ids.rs"), render_macro(ids))?;
    println!(
        "cargo:rerun-if-changed={}",
        catalog_dir.join("en.ftl").display()
    );
    Ok(())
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

fn check_i18n_key_parity(
    catalogs: &[(String, BTreeSet<String>)],
    baseline: &BTreeSet<String>,
) -> Result<(), Box<dyn Error>> {
    if baseline.is_empty() {
        return Err("occluview-i18n/i18n/en.ftl carries no keys".into());
    }
    let mut problems = Vec::new();
    for (tag, keys) in catalogs {
        if tag == "en" {
            continue;
        }
        for key in baseline.difference(keys) {
            problems.push(format!("{tag}: missing key '{key}'"));
        }
        for key in keys.difference(baseline) {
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
