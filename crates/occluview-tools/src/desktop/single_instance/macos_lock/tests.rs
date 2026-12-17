use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

#[test]
fn kernel_lock_selects_secondary_and_releases_with_file_handle() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time follows the Unix epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "occluview-single-instance-{}-{nonce}.lock",
        std::process::id()
    ));

    let primary = acquire_lock_file(path.clone()).expect("first process acquires lock");
    assert!(!primary.is_secondary());

    let secondary = acquire_lock_file(path.clone()).expect("a duplicate is not an error");
    assert!(secondary.is_secondary());
    drop(secondary);

    drop(primary);
    let restarted = acquire_lock_file(path.clone()).expect("lock is released on drop");
    assert!(!restarted.is_secondary());
    drop(restarted);

    assert!(std::fs::remove_file(path).is_ok());
}
