//! Tests for export temporary creation, publication and symlink resolution.

use super::*;

#[cfg(unix)]
#[test]
fn overwrite_resolves_eight_links_and_rejects_a_ninth() {
    use std::os::unix::fs::symlink;
    let directory = tempfile::tempdir().expect("directory");
    let target = directory.path().join("target.obj");
    std::fs::write(&target, b"previous export").expect("target");
    let mut last = target.clone();
    for depth in 1..=9 {
        let link = directory.path().join(format!("link-{depth}.obj"));
        symlink(&last, &link).expect("link");
        if depth <= 8 {
            assert_eq!(
                resolve_overwrite_destination(&link).expect("supported chain"),
                target
            );
        } else {
            let error = resolve_overwrite_destination(&link)
                .expect_err("nine links exceed the chain limit");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        }
        last = link;
    }
}

#[cfg(unix)]
#[test]
fn overwrite_resolves_relative_symlink_targets_against_the_link_directory() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().expect("directory");
    let target = directory.path().join("target.obj");
    std::fs::write(&target, b"previous export").expect("target");
    let first = directory.path().join("first.obj");
    symlink("target.obj", &first).expect("relative link");
    let second = directory.path().join("second.obj");
    symlink("first.obj", &second).expect("relative link in the chain");

    assert_eq!(
        resolve_overwrite_destination(&second).expect("relative chain"),
        target
    );
}

// A component longer than the platform allows cannot be inspected, which is not absence.
#[cfg(unix)]
#[test]
fn an_uninspectable_destination_is_an_error_not_a_missing_file() {
    let path = PathBuf::from("x".repeat(300));
    let error = resolve_overwrite_destination(&path)
        .expect_err("a path the platform cannot inspect must not be treated as absent");
    assert!(
        error.raw_os_error().is_some(),
        "the platform error must survive"
    );
}

#[test]
fn overwrite_temp_files_are_unique_siblings_of_the_destination() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.ply");
    let (first_path, first_file) = create_export_temp(&destination, None).expect("first temp");
    let (second_path, second_file) = create_export_temp(&destination, None).expect("second temp");
    drop(first_file);
    drop(second_file);

    assert_ne!(first_path, second_path);
    assert_eq!(first_path.parent(), destination.parent());
    assert_eq!(second_path.parent(), destination.parent());
    std::fs::remove_file(first_path).expect("remove first temp");
    std::fs::remove_file(second_path).expect("remove second temp");
}

#[test]
fn a_long_destination_file_name_still_gets_a_sibling_temporary() {
    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join(format!("{}.obj", "a".repeat(240)));
    let (temporary, file) =
        create_export_temp(&destination, None).expect("a long destination name");
    drop(file);
    assert_eq!(temporary.parent(), destination.parent());
    std::fs::remove_file(temporary).expect("remove temp");
}

#[cfg(unix)]
#[test]
fn a_staged_overwrite_takes_the_destination_mode() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().expect("temp directory");
    let destination = directory.path().join("scan.obj");
    let (temporary, file) =
        create_export_temp(&destination, Some(std::fs::Permissions::from_mode(0o604)))
            .expect("temporary");
    drop(file);

    assert_eq!(
        std::fs::metadata(&temporary).unwrap().permissions().mode() & 0o777,
        0o604,
        "the staged export must take the destination mode at creation"
    );
    std::fs::remove_file(temporary).expect("remove temp");
}

#[cfg(not(windows))]
#[test]
fn a_publish_without_link_support_still_never_replaces_a_destination() {
    let directory = tempfile::tempdir().expect("temp directory");
    let temporary = directory.path().join("staged.tmp");
    let destination = directory.path().join("scan.obj");
    std::fs::write(&temporary, b"complete export").expect("stage temporary");

    publish_by_exclusive_copy(&temporary, &destination).expect("first publish");
    assert_eq!(
        std::fs::read(&destination).expect("read export"),
        b"complete export"
    );
    assert!(
        !temporary.exists(),
        "a published export consumes its staged temporary"
    );

    std::fs::write(&temporary, b"second export").expect("stage second temporary");
    let error = publish_by_exclusive_copy(&temporary, &destination)
        .expect_err("an existing destination is never replaced");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::AlreadyExists,
        "a collision must stay classifiable for the batch retry"
    );
    assert_eq!(
        std::fs::read(&destination).expect("read export"),
        b"complete export",
        "the first export survives the second publish"
    );
}

#[cfg(not(windows))]
#[test]
fn publishing_a_new_export_keeps_the_destination_and_temporary_on_collision() {
    let directory = tempfile::tempdir().expect("temp directory");
    let temporary = directory.path().join("staged.tmp");
    let destination = directory.path().join("scan.obj");
    std::fs::write(&temporary, b"new export").expect("stage temporary");
    std::fs::write(&destination, b"existing export").expect("seed destination");

    let error = publish_new_export_file(&temporary, &destination)
        .expect_err("an existing destination must not be replaced");
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read(&destination).expect("read destination"),
        b"existing export"
    );
    assert_eq!(
        std::fs::read(&temporary).expect("read temporary"),
        b"new export"
    );
}

// Only AlreadyExists skips the copy fallback.
#[cfg(not(windows))]
#[test]
fn a_link_collision_stays_classified_and_other_failures_fall_back() {
    assert!(!should_publish_by_copy(&std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "a file with that name exists",
    )));
    for kind in [
        std::io::ErrorKind::PermissionDenied,
        std::io::ErrorKind::Unsupported,
        std::io::ErrorKind::Other,
    ] {
        assert!(
            should_publish_by_copy(&std::io::Error::new(kind, "link unavailable")),
            "{kind:?} means the filesystem could not link, so the fallback applies"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_missing_path_and_a_dangling_link_resolve_to_the_missing_target() {
    use std::os::unix::fs::symlink;
    let directory = tempfile::tempdir().expect("directory");
    let missing = directory.path().join("missing.obj");
    assert_eq!(
        resolve_overwrite_destination(&missing).expect("missing path"),
        missing
    );
    let link = directory.path().join("link.obj");
    symlink("missing.obj", &link).expect("dangling link");
    assert_eq!(
        resolve_overwrite_destination(&link).expect("dangling link"),
        missing
    );
}

#[cfg(unix)]
#[test]
fn a_failed_copy_publish_removes_the_partial_destination() {
    let directory = tempfile::tempdir().expect("temp directory");
    let temporary = directory.path().join("staged.tmp");
    std::fs::create_dir(&temporary).expect("directory source");
    let destination = directory.path().join("scan.obj");

    let error =
        publish_by_exclusive_copy(&temporary, &destination).expect_err("copying a directory fails");
    assert_ne!(
        error.kind(),
        std::io::ErrorKind::AlreadyExists,
        "the destination was newly created by this publish"
    );
    assert!(
        !destination.exists(),
        "a failed copy must remove the destination it created"
    );
    assert!(
        temporary.exists(),
        "the staged source stays for the caller to remove"
    );
}
