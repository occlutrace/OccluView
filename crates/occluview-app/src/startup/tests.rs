use std::path::Path;

use super::*;

/// `name` in the directory of the test process.
fn in_working_directory(name: impl AsRef<Path>) -> PathBuf {
    std::env::current_dir()
        .expect("the test process has a working directory")
        .join(name)
}

#[test]
fn a_relative_path_is_tied_to_the_directory_it_was_typed_in() {
    let parsed = parse_args_from(["scan.stl", "./case/upper.ply", "../lower.ply"]);
    assert_eq!(
        parsed.files,
        vec![
            in_working_directory("scan.stl"),
            in_working_directory("case/upper.ply"),
            in_working_directory("../lower.ply"),
        ],
        "another window resolves a relative path in its own directory"
    );
    assert!(parsed.files.iter().all(|path| path.is_absolute()));
}

#[test]
fn an_absolute_path_is_kept_as_typed() {
    let typed = in_working_directory("case").join("scan.stl");
    let parsed = parse_args_from([typed.as_os_str()]);
    assert_eq!(parsed.files, vec![typed]);
}

#[test]
fn version_and_shell_refresh_flags_do_not_become_files() {
    let parsed = parse_args_from([
        "--help",
        "--shell-refresh",
        "--version",
        "--diagnostics",
        "scan.stl",
    ]);
    assert!(parsed.help);
    assert!(parsed.shell_refresh);
    assert!(parsed.version);
    assert!(parsed.diagnostics);
    assert_eq!(parsed.files, vec![in_working_directory("scan.stl")]);
}

#[test]
fn short_version_flag_and_flag_order_are_preserved() {
    let parsed = parse_args_from(["a.obj", "-V", "--shell-refresh", "b.stl"]);
    assert!(parsed.version);
    assert!(parsed.shell_refresh);
    assert_eq!(
        parsed.files,
        vec![in_working_directory("a.obj"), in_working_directory("b.stl")]
    );
}

#[test]
fn help_flags_do_not_become_files() {
    let parsed = parse_args_from(["-h", "--help", "scan.stl"]);
    assert!(parsed.help);
    assert_eq!(parsed.files, vec![in_working_directory("scan.stl")]);
}

#[test]
fn no_arguments_yields_no_flags_and_no_files() {
    assert_eq!(
        parse_args_from(Vec::<String>::new()),
        StartupArgs::default()
    );
}

#[test]
fn file_extensions_are_lowercase_sorted_and_deduplicated() {
    let files = vec![
        PathBuf::from("B.STL"),
        PathBuf::from("a.obj"),
        PathBuf::from("c.stl"),
        PathBuf::from("no-extension"),
    ];
    assert_eq!(file_extensions(&files), vec!["obj", "stl"]);
}

#[cfg(unix)]
#[test]
fn non_utf8_file_names_survive_verbatim() {
    use std::os::unix::ffi::OsStrExt;
    let raw = OsStr::from_bytes(b"scan-\xff.stl");
    let parsed = parse_args_from([raw]);
    assert!(!parsed.version && !parsed.shell_refresh);
    assert_eq!(parsed.files, vec![in_working_directory(raw)]);
}
