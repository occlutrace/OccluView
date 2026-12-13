use anyhow::{Result, anyhow};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::export;
use crate::{FileArgument, print_usage, take_file_argument, take_path_argument};

/// `convert <file> -o output.{stl|ply|obj}`
pub(crate) fn cmd_convert(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let input: PathBuf = match take_file_argument(args, "convert")? {
        FileArgument::Help => {
            print_usage();
            return Ok(());
        }
        FileArgument::Path(path) => path,
    };
    let mut output: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o" | "--output") => {
                output = Some(take_path_argument(args, "-o")?);
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }

    let output = export::normalize_output_path(
        output.ok_or_else(|| anyhow!("convert: missing -o <output-path>"))?,
    );
    let (format, report) = export::convert_file(&input, &output)?;
    export::print_write_warnings(&report);
    eprintln!(
        "Converted {} -> {} ({format:?})",
        input.display(),
        output.display()
    );
    Ok(())
}
