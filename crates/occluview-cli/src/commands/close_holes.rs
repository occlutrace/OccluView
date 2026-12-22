//! Close holes command parsing and output.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, anyhow};

use crate::export;
use crate::{parse_units, take_file_or_usage, take_path_argument, take_utf8_argument};

/// Parse `--limit-mm` as a finite positive rim perimeter cap in millimeters.
pub(crate) fn parse_limit_mm(arguments: &str) -> Result<f32> {
    let limit: f32 = arguments.parse().context("--limit-mm must be a number")?;
    if !limit.is_finite() || limit <= 0.0 {
        return Err(anyhow!("--limit-mm must be a finite positive number"));
    }
    Ok(limit)
}

/// `close-holes <file> -o out.stl [--limit-mm N] [--units mm|m]`: close holes and rewrite
/// the mesh, replacing an existing output.
pub(crate) fn cmd_close_holes(args: &mut impl Iterator<Item = OsString>) -> Result<()> {
    let Some(input) = take_file_or_usage(args, "close-holes")? else {
        return Ok(());
    };
    let mut output: Option<PathBuf> = None;
    let mut limit_mm: Option<f32> = None;
    let mut units = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(flag @ ("-o" | "--output")) => {
                output = Some(take_path_argument(args, flag)?);
            }
            Some("--limit-mm") => {
                limit_mm = Some(parse_limit_mm(&take_utf8_argument(args, "--limit-mm")?)?);
            }
            Some("--units") => {
                units = Some(parse_units(&take_utf8_argument(args, "--units")?)?);
            }
            Some(other) => return Err(anyhow!("unknown flag: {other}")),
            None => return Err(anyhow!("unknown non-UTF-8 flag")),
        }
    }
    let output = output.ok_or_else(|| anyhow!("close-holes: missing -o <output-path>"))?;

    let (report, write_report) = export::close_holes_file(&input, &output, limit_mm, units)?;
    export::print_write_warnings(&write_report);
    println!("File:               {}", input.display());
    println!(
        "Input:              verts={} tris={}",
        report.input_vertices, report.input_triangles
    );
    println!(
        "Output:             verts={} tris={}",
        report.output_vertices, report.output_triangles
    );
    println!("Closed holes:       {}", report.filled_holes);
    println!("Healed nicks:       {}", report.healed_rims);
    println!("Skipped (border):   {}", report.skipped_border_rims);
    println!("Skipped (oversize): {}", report.skipped_oversize_rims);
    println!("Skipped (damaged):  {}", report.skipped_damaged_rims);
    println!("Wrote:              {}", output.display());
    Ok(())
}
