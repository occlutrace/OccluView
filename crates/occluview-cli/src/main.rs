//! Headless OccluView CLI: thumbnails, conversion, hole closing, and mesh statistics.
#![doc = include_str!("../README.md")]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "CLI writes command results to stdout and diagnostics to stderr"
)]
// The Windows thumbnail replacement is the crate's only FFI; its module opts back in.
#![deny(unsafe_code)]

mod commands;
mod export;
mod png_output;

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Result, anyhow};

use occluview_core::SourceUnit;

fn main() {
    install_tracing();
    let exit_code = match run() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error:#}");
            1
        }
    };
    std::process::exit(exit_code);
}

fn install_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    // Best-effort logging setup, an existing global subscriber is left in place.
    drop(
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .with_writer(std::io::stderr)
            .compact()
            .try_init(),
    );
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let Some(subcommand) = args.next() else {
        print_usage();
        return Ok(());
    };

    match subcommand.to_str() {
        Some("thumbnail") => commands::thumbnail::cmd_thumbnail(&mut args),
        Some("convert") => commands::convert::cmd_convert(&mut args),
        Some("close-holes") => commands::close_holes::cmd_close_holes(&mut args),
        Some("info") => commands::info::cmd_info(&mut args),
        Some("help" | "--help" | "-h") => {
            print_usage();
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("occluview-cli {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(other) => {
            print_usage_with_error();
            Err(anyhow!("unknown subcommand: {other}"))
        }
        None => {
            print_usage_with_error();
            Err(anyhow!("subcommand is not valid UTF-8"))
        }
    }
}

#[derive(Debug)]
enum FileArgument {
    Path(PathBuf),
    Help,
}

fn take_file_argument(
    args: &mut impl Iterator<Item = OsString>,
    subcommand: &str,
) -> Result<FileArgument> {
    let argument = args
        .next()
        .ok_or_else(|| anyhow!("{subcommand}: missing <file> argument"))?;
    match argument.to_str() {
        Some("-h" | "--help") => Ok(FileArgument::Help),
        Some(flag) if flag.starts_with('-') => Err(anyhow!(
            "{subcommand}: expected a file path, got the flag {flag}; the file comes first"
        )),
        Some(_) | None => Ok(FileArgument::Path(PathBuf::from(argument))),
    }
}

fn take_file_or_usage(
    args: &mut impl Iterator<Item = OsString>,
    subcommand: &str,
) -> Result<Option<PathBuf>> {
    match take_file_argument(args, subcommand)? {
        FileArgument::Help => {
            print_usage();
            Ok(None)
        }
        FileArgument::Path(path) => Ok(Some(path)),
    }
}

fn take_path_argument(args: &mut impl Iterator<Item = OsString>, option: &str) -> Result<PathBuf> {
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("{option} requires a path"))
}

fn take_utf8_argument(args: &mut impl Iterator<Item = OsString>, option: &str) -> Result<String> {
    let value = args
        .next()
        .ok_or_else(|| anyhow!("{option} requires a value"))?;
    value
        .into_string()
        .map_err(|_| anyhow!("{option} value is not valid UTF-8"))
}

/// Parse `--units` as the unit of a file whose own declaration is ambiguous.
fn parse_units(value: &str) -> Result<SourceUnit> {
    match value {
        "mm" => Ok(SourceUnit::Millimeters),
        "m" => Ok(SourceUnit::Meters),
        other => Err(anyhow!("--units must be mm or m, not {other}")),
    }
}

fn print_usage() {
    println!("{USAGE_TEXT}");
}

fn print_usage_with_error() {
    eprintln!("{USAGE_TEXT}");
}

const USAGE_TEXT: &str = "occluview-cli - headless OccluView\n\
         \n\
         USAGE:\n    \
         occluview-cli <SUBCOMMAND> [ARGS]\n\
         \n\
         SUBCOMMANDS:\n    \
         thumbnail <file> [-o out.png] [--size N]   Render a thumbnail (same path as the Explorer extension)\n    \
         convert   <file> -o output.{stl|ply|obj}   Convert a mesh into STL / PLY / OBJ\n    \
         close-holes <file> -o out.stl [--limit-mm N] Close holes (whole-mesh) and write the result\n    \
         \u{20}                                         convert and close-holes also take --units mm|m, required for glTF\n    \
         info      <file> [file...]                 Print format / counts / bbox\n    \
         help                                       Show this message\n    \
         --version | -V                             Print the version and exit\n\
         \n\
         Every subcommand takes its file first; -h or --help in that position\n\
         prints this message instead of naming a file.";

#[cfg(test)]
mod tests;
