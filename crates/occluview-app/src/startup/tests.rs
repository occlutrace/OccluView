use super::*;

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
    assert_eq!(parsed.files, vec![PathBuf::from("scan.stl")]);
}

#[test]
fn short_version_flag_and_flag_order_are_preserved() {
    let parsed = parse_args_from(["a.obj", "-V", "--shell-refresh", "b.stl"]);
    assert!(parsed.version);
    assert!(parsed.shell_refresh);
    assert_eq!(
        parsed.files,
        vec![PathBuf::from("a.obj"), PathBuf::from("b.stl")]
    );
}

#[test]
fn help_flags_do_not_become_files() {
    let parsed = parse_args_from(["-h", "--help", "scan.stl"]);
    assert!(parsed.help);
    assert_eq!(parsed.files, vec![PathBuf::from("scan.stl")]);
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
    assert_eq!(parsed.files, vec![PathBuf::from(raw)]);
}
