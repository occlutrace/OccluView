//! What may leave this process as an open request.

use super::*;

#[test]
fn a_path_without_its_directory_is_never_handed_over() {
    // The receiving window would look for it in its own directory.
    let absolute = std::env::temp_dir().join("scan.stl");
    let request = OpenRequest {
        paths: vec![absolute, PathBuf::from("scan.stl")],
        activation_token: None,
    };
    let error = check_paths_are_absolute(&request).expect_err("a relative path is ambiguous");
    assert!(error.to_string().contains("scan.stl"), "{error}");
}
