//! Startup argument parsing and single-instance open-state helpers; no windowing or file I/O.

use std::ffi::OsStr;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

/// Parsed process arguments: launcher flags plus candidate file paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StartupArgs {
    flags: StartupRequestFlags,
    /// Candidate file paths in argument order.
    pub(crate) files: Vec<PathBuf>,
}

/// Parsed launcher flags, grouped to keep [`StartupArgs`] readable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StartupRequestFlags {
    /// Usage output requested with `--help` or `-h`.
    pub(crate) help: bool,
    /// A shell refresh requested with `--shell-refresh`.
    pub(crate) shell_refresh: bool,
    detailed: StartupDetailFlags,
}

/// Version and diagnostics launcher flags.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StartupDetailFlags {
    /// Version output requested with `--version` or `-V`.
    pub(crate) version: bool,
    /// Diagnostics output requested with `--diagnostics`.
    pub(crate) diagnostics: bool,
}

impl Deref for StartupRequestFlags {
    type Target = StartupDetailFlags;

    fn deref(&self) -> &Self::Target {
        &self.detailed
    }
}

impl DerefMut for StartupRequestFlags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.detailed
    }
}

impl Deref for StartupArgs {
    type Target = StartupRequestFlags;

    fn deref(&self) -> &Self::Target {
        &self.flags
    }
}

impl DerefMut for StartupArgs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.flags
    }
}

/// Parse launcher flags and file paths from argument values after the executable name.
fn parse_args_from<I, S>(args: I) -> StartupArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut parsed = StartupArgs::default();
    for arg in args {
        // Flags are matched on the lossy string; file paths keep the original bytes.
        let os = arg.as_ref();
        match os.to_string_lossy().as_ref() {
            "--help" | "-h" => parsed.help = true,
            "--shell-refresh" => parsed.shell_refresh = true,
            "--version" | "-V" => parsed.version = true,
            "--diagnostics" => parsed.diagnostics = true,
            _ => parsed.files.push(PathBuf::from(os)),
        }
    }
    parsed
}

/// Parse the process arguments, skipping the executable name.
pub(crate) fn parse_args() -> StartupArgs {
    parse_args_from(std::env::args_os().skip(1))
}

/// Distinct lowercase extensions of `files`, sorted.
pub(crate) fn file_extensions(files: &[PathBuf]) -> Vec<String> {
    let mut extensions: Vec<String> = files
        .iter()
        .filter_map(|path| path.extension())
        .filter_map(OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .collect();
    extensions.sort();
    extensions.dedup();
    extensions
}

#[cfg(test)]
mod tests {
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
}
