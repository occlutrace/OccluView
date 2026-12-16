//! Recent-files persistence in the application state directory.

use std::path::PathBuf;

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
    match std::fs::read_to_string(&path) {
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
    crate::desktop::app_paths::app_state_dir().map(|base| base.join(RECENT_FILES_FILE))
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

fn ensure_recent_files_directory(path: &std::path::Path) -> bool {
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
    if let Err(e) = std::fs::write(path, stored) {
        tracing::warn!(error = ?e, "recent files save failed");
    }
    #[cfg(windows)]
    if let Err(e) = crate::desktop::jump_list::publish_recent_files(recent_files) {
        tracing::warn!(error = ?e, "jump list update failed");
    }
}

pub(crate) fn recent_scene_label(entry: &RecentEntry) -> String {
    entry.scene_title()
}

pub(crate) fn recent_scene_hover(entry: &RecentEntry) -> String {
    entry.hover_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_future_format_stays_read_only_until_explicit_clear() {
        let loaded = decode_recent_files(4, "\0occluview-recent-v3:abcd");

        assert!(loaded.recent_files.is_empty());
        assert!(!loaded.may_write_recent);
    }

    #[test]
    fn unsupported_v2_version_stays_read_only_until_explicit_clear() {
        let platform = if cfg!(unix) {
            "unix_bytes"
        } else if cfg!(windows) {
            "windows_utf16"
        } else {
            "other_encoded"
        };
        let stored = format!(
            "\0occluview-recent-v2:{{\"platform\":\"{platform}\",\"version\":3,\"entries\":[[[97]]]}}"
        );

        let loaded = decode_recent_files(4, &stored);

        assert!(loaded.recent_files.is_empty());
        assert!(!loaded.may_write_recent);
    }

    #[test]
    fn recent_scene_label_uses_primary_file_and_extra_count() {
        let mut recent = RecentFiles::new(4);
        recent.push_paths(&[
            PathBuf::from(r"C:\cases\upper.stl"),
            PathBuf::from(r"C:\cases\lower.ply"),
        ]);

        let Some(entry) = recent.entries().first() else {
            panic!("required test setup or expected result was missing");
        };

        assert_eq!(recent_scene_label(entry), "upper.stl +1");
        assert_eq!(
            recent_scene_hover(entry),
            "C:\\cases\\upper.stl\nC:\\cases\\lower.ply"
        );
    }
}
