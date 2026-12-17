//! Windows Jump List item model.
//!
//! Platform independent, so titles and quoting are testable off Windows.

use std::path::{Path, PathBuf};

use crate::desktop::recent_files::{RecentEntry, RecentFiles};
use crate::i18n::{LocaleManager, message_id};

/// Localized Jump List category label for recent scenes.
pub(super) fn recent_scans_category(locale: &LocaleManager) -> String {
    locale.tr(message_id!("jump-list-recent-scans"))
}

/// One Jump List entry for a recent scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct JumpListItem {
    /// Jump List label: primary file name and extra-path count.
    pub(super) title: String,
    /// One full path per line in scene order.
    pub(super) tooltip: String,
    /// UTF-16 Windows command-line arguments that reopen the scene.
    pub(super) arguments: Vec<u16>,
}

impl RecentFiles {
    /// Up to `limit` entries in most-recent-first order.
    #[must_use]
    pub(super) fn jump_list_items(&self, limit: usize) -> Vec<JumpListItem> {
        self.entries()
            .iter()
            .take(limit)
            .map(jump_list_item)
            .collect()
    }
}

fn jump_list_item(entry: &RecentEntry) -> JumpListItem {
    JumpListItem {
        title: entry.scene_title(),
        tooltip: entry.hover_text(),
        arguments: command_line_for_paths(entry.paths()),
    }
}

fn command_line_for_paths(paths: &[PathBuf]) -> Vec<u16> {
    windows_command_line_for_wide_paths(paths.iter().map(|path| path_to_wide(path)))
}

fn windows_command_line_for_wide_paths(paths: impl IntoIterator<Item = Vec<u16>>) -> Vec<u16> {
    let mut command_line = Vec::new();
    for (index, path) in paths.into_iter().enumerate() {
        if index > 0 {
            command_line.push(u16::from(b' '));
        }
        command_line.extend(quote_windows_arg(&path));
    }
    command_line
}

#[cfg(windows)]
fn path_to_wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    path.as_os_str().encode_wide().collect()
}

#[cfg(not(windows))]
fn path_to_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().to_string_lossy().encode_utf16().collect()
}

fn quote_windows_arg(arg: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(arg.len() + 2);
    out.push(u16::from(b'"'));
    let mut backslashes = 0;
    for &unit in arg {
        if unit == u16::from(b'\\') {
            backslashes += 1;
            continue;
        }
        if unit == u16::from(b'"') {
            push_backslashes(&mut out, backslashes * 2 + 1);
            out.push(u16::from(b'"'));
            backslashes = 0;
            continue;
        }
        push_backslashes(&mut out, backslashes);
        backslashes = 0;
        out.push(unit);
    }
    push_backslashes(&mut out, backslashes * 2);
    out.push(u16::from(b'"'));
    out
}

fn push_backslashes(out: &mut Vec<u16>, count: usize) {
    for _ in 0..count {
        out.push(u16::from(b'\\'));
    }
}

#[cfg(test)]
mod tests;
