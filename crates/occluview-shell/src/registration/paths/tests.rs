use super::{app_exe_path, sibling_path};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::HSTRING;

fn unique_temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("occluview-{name}-{}-{stamp}", std::process::id()))
}

#[test]
fn sibling_path_returns_none_without_a_directory_separator() {
    assert_eq!(sibling_path(&HSTRING::from("occluview.exe"), "icon.ico"), None);
}

#[test]
fn app_exe_path_requires_the_executable_beside_the_dll() {
    let dir = unique_temp_dir("paths");
    fs::create_dir_all(&dir).expect("temp dir should be created");
    let dll = HSTRING::from(dir.join("occluview_shell.dll").to_string_lossy().as_ref());
    assert_eq!(app_exe_path(&dll), None);

    fs::write(dir.join(crate::APP_EXE_NAME), b"exe").expect("exe fixture should be written");
    assert_eq!(app_exe_path(&dll), sibling_path(&dll, crate::APP_EXE_NAME));

    let _ = fs::remove_dir_all(&dir);
}
