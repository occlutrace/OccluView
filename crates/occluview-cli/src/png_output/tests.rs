//! Tests for PNG thumbnail naming and atomic publication.

#![allow(
    clippy::expect_used,
    reason = "PNG output tests assert fixture setup and decoded images with expect"
)]

use std::path::PathBuf;

use super::{implicit_path, normalize_path, write_atomically};

#[test]
fn thumbnail_output_is_png_and_keeps_its_exact_name() {
    assert_eq!(
        normalize_path(PathBuf::from("scan.png.png")).expect("png"),
        PathBuf::from("scan.png.png")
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
    let destination = implicit_path(&directory.path().join("scan.obj")).expect("implicit name");
    std::fs::write(&destination, b"companion created during rendering").expect("concurrent image");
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

#[test]
fn write_atomically_publishes_a_long_destination_name() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join(format!("{}.png", "a".repeat(240)));
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
    write_atomically(&destination, &image, false).expect("long destination name");
    assert_eq!(
        image::open(&destination)
            .expect("decode published thumbnail")
            .width(),
        2
    );
    assert_eq!(
        std::fs::read_dir(directory.path())
            .expect("read directory")
            .count(),
        1
    );
}

#[cfg(unix)]
#[test]
fn implicit_thumbnail_naming_steps_aside_a_dangling_symlink() {
    let directory = tempfile::tempdir().expect("temp directory");
    std::os::unix::fs::symlink(
        "missing-target.png",
        directory.path().join("scan-thumb.png"),
    )
    .expect("dangling symlink");
    let destination = implicit_path(&directory.path().join("scan.obj")).expect("implicit name");
    assert_eq!(destination, directory.path().join("scan-thumb-2.png"));
}

#[test]
fn implicit_thumbnail_naming_avoids_the_same_stem_companion_name() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = implicit_path(&directory.path().join("scan.obj")).expect("implicit name");
    assert_eq!(destination, directory.path().join("scan-thumb.png"));
}

#[test]
fn implicit_thumbnail_naming_uses_the_indexed_suffix_when_earlier_alternatives_are_occupied() {
    let directory = tempfile::tempdir().expect("temp directory");
    std::fs::write(directory.path().join("scan-thumb.png"), b"occupied thumb")
        .expect("seed thumb image");
    let destination = implicit_path(&directory.path().join("scan.obj")).expect("implicit name");
    assert_eq!(destination, directory.path().join("scan-thumb-2.png"));
}

#[cfg(unix)]
#[test]
fn overwrite_thumbnail_publication_follows_a_symlink_target() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().expect("temp directory");
    let target = directory.path().join("target.png");
    let link = directory.path().join("scan.png");
    std::fs::write(&target, b"symlink target").expect("seed target image");
    symlink(&target, &link).expect("symlink");
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 8, 7, 255]));
    write_atomically(&link, &image, true).expect("publish through symlink");
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("inspect link")
            .file_type()
            .is_symlink()
    );
    assert_eq!(image::open(&target).expect("decode target").width(), 2);
}

#[cfg(unix)]
#[test]
fn overwrite_thumbnail_publication_keeps_the_destination_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.png");
    std::fs::write(&destination, b"previous thumbnail").expect("seed thumbnail");
    let probe = directory.path().join("probe");
    std::fs::write(&probe, b"").expect("mode probe");
    let default_mode = std::fs::metadata(&probe)
        .expect("probe metadata")
        .permissions()
        .mode()
        & 0o777;
    let original_mode = if default_mode == 0o600 { 0o640 } else { 0o600 };
    std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(original_mode))
        .expect("set destination mode");
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));

    write_atomically(&destination, &image, true).expect("publish thumbnail");

    let published_mode = std::fs::metadata(&destination)
        .expect("published metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        published_mode, original_mode,
        "overwrite must keep the destination permissions"
    );
}

#[cfg(unix)]
#[test]
fn implicit_thumbnail_naming_keeps_a_non_utf8_stem_when_stepping_aside() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let directory = tempfile::tempdir().expect("temp directory");
    std::fs::write(
        directory
            .path()
            .join(OsString::from_vec(b"scan\xff-thumb.png".to_vec())),
        b"occupied image",
    )
    .expect("seed occupied image");
    let input = directory
        .path()
        .join(OsString::from_vec(b"scan\xff.obj".to_vec()));

    let destination = implicit_path(&input).expect("implicit name");

    assert_eq!(
        destination,
        directory
            .path()
            .join(OsString::from_vec(b"scan\xff-thumb-2.png".to_vec()))
    );
}

// A 250-byte scan name is legal (NAME_MAX is 255); the implicit sibling name must also fit.
#[test]
fn audit_cli_046_1_implicit_thumbnail_name_fits_the_component_limit() {
    let directory = tempfile::tempdir().expect("temp directory");
    let stem = "a".repeat(246);
    let input = directory.path().join(format!("{stem}.stl"));
    std::fs::write(&input, b"legal scan name").expect("seed input");
    let destination = implicit_path(&input).expect("implicit name");
    let file_name = destination
        .file_name()
        .expect("implicit path must name a file")
        .to_string_lossy();
    assert!(
        file_name.len() <= 255,
        "a 250-byte input must yield a component of at most 255 bytes, got {}",
        file_name.len()
    );
    let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
    write_atomically(&destination, &image, false).expect("implicit thumbnail must be publishable");
}
