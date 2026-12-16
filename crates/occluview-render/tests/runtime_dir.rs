//! Private runtime-directory tests.

#![cfg(unix)]
#![allow(
    clippy::expect_used,
    reason = "runtime-dir tests assert directory setup and render output"
)]

mod common;

use std::os::unix::fs::PermissionsExt;

use common::{create_private_runtime_dir, refuse_symlinked_runtime_dir};

#[test]
fn a_symlinked_test_runtime_dir_is_refused_without_touching_the_target() {
    let unique = format!("occluview-runtime-symlink-{}", std::process::id());
    let victim = std::env::temp_dir().join(format!("{unique}-victim"));
    let link = std::env::temp_dir().join(format!("{unique}-link"));
    std::fs::create_dir_all(&victim).expect("create victim dir");
    std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o750))
        .expect("set victim mode");
    std::os::unix::fs::symlink(&victim, &link).expect("create symlink");

    let outcome = std::panic::catch_unwind(|| refuse_symlinked_runtime_dir(&link));
    let mode = std::fs::metadata(&victim)
        .expect("read victim metadata")
        .permissions()
        .mode()
        & 0o777;
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir(&victim);

    assert!(outcome.is_err(), "a symlinked runtime dir must be refused");
    assert_eq!(mode, 0o750, "the symlink target must keep its mode");
}

#[test]
fn create_private_runtime_dir_refuses_a_symlink_without_chmodding_the_target() {
    let unique = format!("occluview-runtime-create-symlink-{}", std::process::id());
    let victim = std::env::temp_dir().join(format!("{unique}-victim"));
    let link = std::env::temp_dir().join(format!("{unique}-link"));
    std::fs::create_dir_all(&victim).expect("create victim dir");
    std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o750))
        .expect("set victim mode");
    std::os::unix::fs::symlink(&victim, &link).expect("create symlink");

    let outcome = std::panic::catch_unwind(|| create_private_runtime_dir(&link));
    let mode = std::fs::metadata(&victim)
        .expect("read victim metadata")
        .permissions()
        .mode()
        & 0o777;
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir(&victim);

    assert!(outcome.is_err(), "a symlinked runtime dir must be refused");
    assert_eq!(mode, 0o750, "the symlink target must keep its mode");
}

#[test]
fn create_private_runtime_dir_refuses_an_existing_directory_that_is_not_private() {
    let unique = format!("occluview-runtime-mode-{}", std::process::id());
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).expect("create test dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750))
        .expect("set test dir mode");
    let outcome = std::panic::catch_unwind(|| create_private_runtime_dir(&dir));
    let mode = std::fs::metadata(&dir)
        .expect("read test dir metadata")
        .permissions()
        .mode()
        & 0o777;
    let _ = std::fs::remove_dir(&dir);
    assert!(
        outcome.is_err(),
        "a non-private runtime dir must be refused"
    );
    assert_eq!(mode, 0o750, "the existing directory must keep its mode");
}
