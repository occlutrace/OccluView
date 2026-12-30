//! Recent-files persistence in the application state directory.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::desktop::recent_files::{RecentEntry, RecentFiles, RecentFilesDecode};

const RECENT_FILES_FILE: &str = "recent-files.txt";

pub(crate) struct LoadedRecentFiles {
    pub(crate) recent_files: RecentFiles,
    pub(crate) may_write_recent: bool,
}

pub(crate) fn load_recent_files(limit: usize) -> LoadedRecentFiles {
    let Some(path) = recent_files_path() else {
        return LoadedRecentFiles {
            recent_files: RecentFiles::new(limit),
            may_write_recent: true,
        };
    };
    let loaded = occluview_formats::read_regular_file(&path).and_then(|bytes| {
        String::from_utf8(bytes).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "recent files list is not valid UTF-8",
            )
        })
    });
    match loaded {
        Ok(stored) => decode_recent_files(limit, &stored),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => LoadedRecentFiles {
            recent_files: RecentFiles::new(limit),
            may_write_recent: true,
        },
        Err(error) => {
            // Log only the error kind; the list holds scan paths.
            tracing::warn!(
                kind = ?error.kind(),
                "could not read the recent files list"
            );
            LoadedRecentFiles {
                recent_files: RecentFiles::new(limit),
                may_write_recent: false,
            }
        }
    }
}

fn decode_recent_files(limit: usize, stored: &str) -> LoadedRecentFiles {
    match RecentFiles::deserialize_storage(limit, stored) {
        RecentFilesDecode::Supported(recent_files) => LoadedRecentFiles {
            recent_files,
            may_write_recent: true,
        },
        RecentFilesDecode::Unsupported => {
            tracing::warn!(
                "stored recent files format is unsupported; preserving it until Clear Recent"
            );
            LoadedRecentFiles {
                recent_files: RecentFiles::new(limit),
                may_write_recent: false,
            }
        }
    }
}

fn recent_files_path() -> Option<PathBuf> {
    crate::desktop::paths::app_state_dir().map(|base| base.join(RECENT_FILES_FILE))
}

fn serialize_recent_files(recent_files: &RecentFiles) -> Option<String> {
    match recent_files.serialize() {
        Ok(stored) => Some(stored),
        Err(error) => {
            tracing::warn!(
                kind = ?error.classify(),
                "recent files serialization failed"
            );
            None
        }
    }
}

fn ensure_recent_files_directory(path: &Path) -> bool {
    if let Some(parent) = path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(error = ?e, "recent files directory create failed");
        return false;
    }
    true
}

pub(crate) fn save_recent_files(recent_files: &RecentFiles, may_write_recent: bool) {
    if !may_write_recent {
        return;
    }
    let Some(stored) = serialize_recent_files(recent_files) else {
        return;
    };
    let Some(path) = recent_files_path() else {
        return;
    };
    if !ensure_recent_files_directory(&path) {
        return;
    }
    if let Err(e) = write_recent_files(&path, &stored) {
        tracing::warn!(error = ?e, "recent files save failed");
    }
    #[cfg(windows)]
    if let Err(e) = crate::desktop::jump_list::publish_recent_files(recent_files) {
        tracing::warn!(error = ?e, "jump list update failed");
    }
}

fn write_recent_files(path: &Path, stored: &str) -> std::io::Result<()> {
    let temporary = path.with_extension("txt.tmp");
    if let Err(error) = write_fresh_file(&temporary, stored.as_bytes()) {
        occluview_formats::remove_best_effort(&temporary);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temporary, path) {
        occluview_formats::remove_best_effort(&temporary);
        return Err(error);
    }
    Ok(())
}

/// Write and flush `bytes` to a new file at `path`, never through a link left there.
pub(crate) fn write_fresh_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    occluview_formats::remove_best_effort(path);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

pub(crate) fn recent_scene_label(entry: &RecentEntry) -> String {
    entry.scene_title()
}

pub(crate) fn recent_scene_hover(entry: &RecentEntry) -> String {
    entry.hover_text()
}

#[cfg(test)]
mod tests;
