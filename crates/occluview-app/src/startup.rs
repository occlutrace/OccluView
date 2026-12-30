//! Startup argument parsing and single-instance open-state helpers; no windowing or file reads.

use std::ffi::OsStr;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;

/// Parsed process arguments: launcher flags plus candidate file paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StartupArgs {
    flags: StartupRequestFlags,
    /// Candidate file paths in argument order, absolute.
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
/// A relative path is tied to the current directory here, because a running window that takes
/// the request over has another one.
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
            _ => {
                let path = PathBuf::from(os);
                parsed
                    .files
                    .push(std::path::absolute(&path).unwrap_or(path));
            }
        }
    }
    parsed
}

/// Parse the process arguments, skipping the executable name.
pub(crate) fn parse_args() -> StartupArgs {
    parse_args_from(std::env::args_os().skip(1))
}

/// Distinct lowercase extensions of `files`, sorted; names outside the open list become `other`.
pub(crate) fn file_extensions(files: &[PathBuf]) -> Vec<String> {
    let mut extensions: Vec<String> = files
        .iter()
        .filter_map(|path| path.extension())
        .map(|extension| {
            let lower = extension.to_string_lossy().to_ascii_lowercase();
            if occluview_formats::V1_OPEN_EXTENSIONS.contains(&lower.as_str()) {
                lower
            } else {
                "other".to_owned()
            }
        })
        .collect();
    extensions.sort();
    extensions.dedup();
    extensions
}

#[cfg(test)]
mod tests;
