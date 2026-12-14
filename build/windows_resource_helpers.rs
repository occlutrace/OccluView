// Shared by Windows build scripts that embed VERSIONINFO; an included file cannot start with an inner doc comment.

use std::env;
use std::fs;
use std::path::PathBuf;

/// Locate `rc.exe`: `$RC`, then `rc.exe` or `llvm-rc` on `PATH`, then the highest-sorting `Windows Kits\10\bin\*\x64\rc.exe` under Program Files.
pub(crate) fn find_resource_compiler() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(rc) = env::var_os("RC") {
        return Ok(PathBuf::from(rc));
    }

    for candidate in ["rc.exe", "llvm-rc.exe", "llvm-rc"] {
        if let Some(path) = find_in_path(candidate) {
            return Ok(path);
        }
    }

    for base in program_files_roots() {
        let bin_root = base.join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(bin_root) else {
            continue;
        };
        let mut candidates = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("x64").join("rc.exe"))
            .filter(|path| path.exists())
            .collect::<Vec<_>>();
        candidates.sort();
        if let Some(path) = candidates.pop() {
            return Ok(path);
        }
    }

    Err("Windows SDK resource compiler rc.exe was not found".into())
}

/// First file named `command` on `PATH`.
pub(crate) fn find_in_path(command: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .map(|path| path.join(command))
        .find(|path| path.is_file())
}

/// `ProgramFiles(x86)` and `ProgramFiles`, in that order, when set.
pub(crate) fn program_files_roots() -> Vec<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect()
}

/// Dotted version's major, minor and patch; a missing or non-numeric part becomes 0.
pub(crate) fn version_tuple(version: &str) -> (u16, u16, u16) {
    let mut parts = version.split('.');
    let major = parse_version_part(parts.next());
    let minor = parse_version_part(parts.next());
    let patch = parse_version_part(parts.next());
    (major, minor, patch)
}

fn parse_version_part(part: Option<&str>) -> u16 {
    part.and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0)
}
