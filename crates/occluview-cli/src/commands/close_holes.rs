use anyhow::{Context, Result, anyhow};
use std::ffi::OsString;
use std::path::PathBuf;

use crate::export;
use crate::{FileArgument, print_usage, take_file_argument, take_path_argument, take_utf8_argument};

pub(crate) fn parse_limit_mm(arguments: &str) -> Result<f32> {
    let limit: f32 = arguments.parse().context("--limit-mm must be a number")?;
    if !limit.is_finite() || limit < 0.0 {
        return Err(anyhow!("--limit-mm must be a finite non-negative number"));
    }
    Ok(limit)
}

/// `close-holes <file> -o out.stl [--limit-mm N]` - run Close Holes headlessly
/// and print the resulting edit report.
pub(crate) fn cmd_close_holes(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let input: PathBuf = match take_file_argument(args, "close-holes")? {
        FileArgument::Help => {
            print_usage();
            return Ok(());
        }
        FileArgument::Path(path) => path,
    };
    let mut output: Option<PathBuf> = None;
    let mut limit_mm: Option<f32> = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-o" | "--output") => {
                output = Some(take_path_argument(args, "-o")?);
            }
            Some("--limit-mm") => {
                limit_mm = Some(parse_limit_mm(&take_utf8_argument(args, "--limit-mm")?)?);
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }
    let output = export::normalize_output_path(
        output.ok_or_else(|| anyhow!("close-holes: missing -o <output-path>"))?,
    );

    let (report, write_report) = export::close_holes_file(&input, &output, limit_mm)?;
    export::print_write_warnings(&write_report);
    println!("File:              {}", input.display());
    println!(
        "Input:             verts={} tris={}",
        report.input_vertices, report.input_triangles
    );
    println!(
        "Output:            verts={} tris={}",
        report.output_vertices, report.output_triangles
    );
    println!("Closed holes:      {}", report.filled_holes);
    println!("Healed nicks:      {}", report.healed_rims);
    println!("Skipped (border):  {}", report.skipped_border_rims);
    println!("Skipped (oversize):{}", report.skipped_oversize_rims);
    println!("Skipped (damaged): {}", report.skipped_damaged_rims);
    println!("Wrote:             {}", output.display());
    Ok(())
}
