//! Convert command parsing and output.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use occluview_formats::write::normalize_output_path;

use crate::export;
use crate::{take_file_or_usage, take_path_argument};

/// `convert <file> -o output.{stl|ply|obj}`: write the mesh in the output
/// extension's format, overwriting the output.
pub(crate) fn cmd_convert(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let Some(input) = take_file_or_usage(args, "convert")? else {
        return Ok(());
    };
    let mut output: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(flag @ ("-o" | "--output")) => {
                output = Some(take_path_argument(args, flag)?);
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }

    let output =
        normalize_output_path(output.ok_or_else(|| anyhow!("convert: missing -o <output-path>"))?);
    let (format, report) = export::convert_file(&input, &output)?;
    export::print_write_warnings(&report);
    eprintln!(
        "Converted {} -> {} ({})",
        input.display(),
        output.display(),
        format.extension()
    );
    Ok(())
}
