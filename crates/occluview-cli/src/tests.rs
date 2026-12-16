//! CLI argument parsing and usage tests.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "CLI unit tests panic on invalid command arguments and output"
)]

use std::ffi::OsString;
use std::path::PathBuf;

use super::{FileArgument, take_file_argument};
use crate::commands::close_holes::{cmd_close_holes, parse_limit_mm};
use crate::commands::convert::cmd_convert;
use crate::commands::thumbnail::{cmd_thumbnail, validate_thumbnail_size};

#[test]
fn a_flag_where_the_file_belongs_is_refused_instead_of_opened() {
    let mut args = ["-o", "out.png"].into_iter().map(OsString::from);
    let error = take_file_argument(&mut args, "thumbnail")
        .expect_err("a flag must not be accepted as the file to render");
    let message = error.to_string();
    assert!(message.contains("-o"), "{message}");
    assert!(message.contains("thumbnail"), "{message}");
}

#[test]
fn asking_a_subcommand_for_help_prints_help_and_renders_nothing() {
    for flag in ["-h", "--help"] {
        let mut args = std::iter::once(OsString::from(flag));
        let taken =
            take_file_argument(&mut args, "thumbnail").expect("--help must not be an error");
        assert!(
            matches!(taken, FileArgument::Help),
            "{flag} must ask for usage, not name a file to render"
        );
    }
}

#[test]
fn an_ordinary_path_is_still_taken_verbatim() {
    let mut args = std::iter::once(OsString::from("scan.stl"));
    match take_file_argument(&mut args, "info").expect("a plain path is valid") {
        FileArgument::Path(path) => assert_eq!(path, PathBuf::from("scan.stl")),
        FileArgument::Help => panic!("a plain path is not a help request"),
    }
}

#[test]
fn a_missing_file_is_reported_against_the_subcommand_that_wanted_it() {
    let mut args = std::iter::empty();
    let error = take_file_argument(&mut args, "close-holes").expect_err("close-holes needs a file");
    assert!(error.to_string().contains("close-holes"));
}

#[test]
fn a_missing_output_value_names_the_flag_that_was_typed() {
    let mut args = ["scan.stl", "--output"].into_iter().map(OsString::from);
    let error = cmd_thumbnail(&mut args).expect_err("thumbnail needs the --output path");
    assert!(
        error.to_string().contains("--output requires a path"),
        "{error}"
    );

    let mut args = ["scan.obj", "--output"].into_iter().map(OsString::from);
    let error = cmd_convert(&mut args).expect_err("convert needs the --output path");
    assert!(
        error.to_string().contains("--output requires a path"),
        "{error}"
    );

    let mut args = ["scan.stl", "--output"].into_iter().map(OsString::from);
    let error = cmd_close_holes(&mut args).expect_err("close-holes needs the --output path");
    assert!(
        error.to_string().contains("--output requires a path"),
        "{error}"
    );
}

#[test]
fn thumbnail_size_has_a_bounded_allocation_contract() {
    assert_eq!(validate_thumbnail_size("1").expect("minimum"), 1);
    assert_eq!(validate_thumbnail_size("4096").expect("maximum"), 4096);
    assert!(validate_thumbnail_size("0").is_err());
    assert!(validate_thumbnail_size("4097").is_err());
    assert!(validate_thumbnail_size("65535").is_err());
}

#[test]
fn close_holes_limit_rejects_non_finite_and_negative_values() {
    assert!((parse_limit_mm("15.5").expect("finite limit") - 15.5).abs() <= f32::EPSILON);
    assert!(parse_limit_mm("-1").is_err());
    assert!(parse_limit_mm("NaN").is_err());
    assert!(parse_limit_mm("inf").is_err());
}

#[test]
fn close_holes_limit_zero_is_refused() {
    let error = parse_limit_mm("0")
        .expect_err("the kernel requires a positive perimeter")
        .to_string();
    assert!(error.contains("finite positive"), "{error}");
}
