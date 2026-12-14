#![allow(clippy::expect_used, clippy::panic)]

use super::{FileArgument, take_file_argument};
use crate::commands::close_holes::{cmd_close_holes, parse_limit_mm};
use crate::commands::convert::cmd_convert;
use crate::commands::thumbnail::{cmd_thumbnail, validate_thumbnail_size};
use crate::png_output::{implicit_path, normalize_path, write_atomically};
use std::ffi::OsString;
use std::path::PathBuf;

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
    let error =
        take_file_argument(&mut args, "close-holes").expect_err("close-holes needs a file");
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

#[test]
fn thumbnail_output_is_png_and_does_not_duplicate_its_extension() {
    assert_eq!(
        normalize_path(PathBuf::from("scan.png.png")).expect("png"),
        PathBuf::from("scan.png")
    );
    assert!(normalize_path(PathBuf::from("scan.jpg")).is_err());
    assert!(normalize_path(PathBuf::from("scan")).is_err());
}

#[test]
fn thumbnail_overwrite_publishes_a_complete_png_without_a_temp_sibling() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.png");
    std::fs::write(&destination, b"previous thumbnail").expect("seed thumbnail");
    let image = image::RgbaImage::from_pixel(3, 2, image::Rgba([12, 34, 56, 255]));

    write_atomically(&destination, &image, true).expect("publish thumbnail");

    let decoded = image::open(&destination).expect("decode published thumbnail");
    assert_eq!(decoded.width(), 3);
    assert_eq!(decoded.height(), 2);
    assert!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .filter_map(Result::ok)
            .all(|entry| !entry.file_name().to_string_lossy().contains(".occluview-"))
    );
}

#[test]
fn implicit_thumbnail_naming_never_returns_an_occupied_destination() {
    let directory = tempfile::tempdir().expect("temp directory");
    for index in 0..1000 {
        let name = match index {
            0 => "scan.png".to_owned(),
            1 => "scan-thumb.png".to_owned(),
            _ => format!("scan-thumb-{index}.png"),
        };
        std::fs::write(directory.path().join(name), b"existing image").expect("seed image");
    }
    let destination = implicit_path(&directory.path().join("scan.obj"));
    assert!(
        destination.is_err(),
        "exhausted implicit output names must refuse to overwrite"
    );
    assert_eq!(
        std::fs::read(directory.path().join("scan-thumb-999.png")).expect("existing image"),
        b"existing image"
    );
}

#[test]
fn implicit_thumbnail_publication_preserves_a_file_created_during_rendering() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = implicit_path(&directory.path().join("scan.obj"))
        .expect("implicit name");
    std::fs::write(&destination, b"companion created during rendering")
        .expect("concurrent image");
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
    let result = write_atomically(&destination, &image, false);
    assert!(
        result.is_err(),
        "implicit output must refuse a publication collision"
    );
    assert_eq!(
        std::fs::read(&destination).expect("preserved companion"),
        b"companion created during rendering"
    );
    assert_eq!(
        std::fs::read_dir(directory.path())
            .expect("directory")
            .count(),
        1,
        "temporary image must be removed"
    );
}
