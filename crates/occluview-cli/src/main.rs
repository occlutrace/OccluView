//! Headless OccluView CLI: render thumbnails, convert meshes, close holes,
//! and print mesh statistics. Each subcommand takes its file first.
//!
//! `stdout` carries the requested result: usage text, mesh statistics, and the
//! close-holes report. `stderr` carries progress, warnings, and errors. The
//! thumbnail result is a PNG file, not stdout.
//!
//! The exit status is `0` when a request completes and `1` when it fails,
//! including a thumbnail whose render exceeds its budget; that thumbnail still
//! writes its placeholder image.
//!
//! `help`, `--help`, and `-h` print the usage on `stdout`; `--version` prints
//! the crate version.

// CLI tool: stdout and stderr are its output.
#![allow(clippy::print_stdout, clippy::print_stderr)]
// The Windows thumbnail replacement is the crate's only FFI; its module opts back in.
#![deny(unsafe_code)]

mod commands;
mod export;
mod png_output;

use anyhow::{Result, anyhow};
use std::ffi::OsString;
use std::path::PathBuf;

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

/// Initialize diagnostics on stderr at `warn`, overridable with `RUST_LOG`.
fn install_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .compact()
        .try_init();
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

/// Parse the leading file argument without accepting a flag as a path.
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

/// Take the leading file argument; `-h` or `--help` prints the usage and returns `None`.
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
         info      <file> [file...]                 Print format / counts / bbox\n    \
         help                                       Show this message\n    \
         --version | -V                             Print the version and exit\n\
         \n\
         Every subcommand takes its file first; -h or --help in that position\n\
         prints this message instead of naming a file.";

#[cfg(test)]
mod tests;
