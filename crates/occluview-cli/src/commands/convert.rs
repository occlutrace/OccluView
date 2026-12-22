//! Convert command parsing and output.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, anyhow};

use crate::export;
use crate::{parse_units, take_file_or_usage, take_path_argument, take_utf8_argument};

/// `convert <file> -o output.{stl|ply|obj} [--units mm|m]`: write the mesh in the output
/// extension's format, overwriting the output.
pub(crate) fn cmd_convert(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let Some(input) = take_file_or_usage(args, "convert")? else {
        return Ok(());
    };
    let mut output: Option<PathBuf> = None;
    let mut units = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(flag @ ("-o" | "--output")) => {
                output = Some(take_path_argument(args, flag)?);
            }
            Some("--units") => {
                units = Some(parse_units(&take_utf8_argument(args, "--units")?)?);
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }

    let output = output.ok_or_else(|| anyhow!("convert: missing -o <output-path>"))?;
    let (format, report) = export::convert_file(&input, &output, units)?;
    export::print_write_warnings(&report);
    eprintln!(
        "Converted {} -> {} ({})",
        input.display(),
        output.display(),
        format.extension()
    );
    Ok(())
}
