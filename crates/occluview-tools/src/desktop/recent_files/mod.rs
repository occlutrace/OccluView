//! Recent-file list logic for the desktop app.

#[cfg(any(unix, windows))]
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(any(test, feature = "test-support"))]
mod test_support;

const NATIVE_V2_HEADER: &str = "\0occluview-recent-v2:";

const NATIVE_V2_VERSION: u8 = 2;

/// Estimated capacity in bytes reserved per serialized recent entry.
const ENTRY_CAPACITY_ESTIMATE_BYTES: usize = 32;

/// Second character of the percent escape `%25`.
const ESCAPE_PERCENT_SECOND: char = '5';

/// Second character of the tab escape `%09`.
const ESCAPE_TAB_SECOND: char = '9';

#[derive(Serialize, Deserialize)]
#[serde(tag = "platform", deny_unknown_fields)]
enum NativeRecentFilesV2 {
    #[cfg(unix)]
    #[serde(rename = "unix_bytes")]
    UnixBytes {
        version: u8,
        entries: Vec<Vec<Vec<u8>>>,
    },
    #[cfg(windows)]
    #[serde(rename = "windows_utf16")]
    WindowsUtf16Le {
        version: u8,
        entries: Vec<Vec<Vec<u16>>>,
    },
    #[cfg(not(any(unix, windows)))]
    #[serde(rename = "other_encoded")]
    OtherEncoded {
        version: u8,
        entries: Vec<Vec<Vec<u8>>>,
    },
}

/// Decode result for stored recent-file text. `Unsupported` covers a newer
/// version, another platform's envelope, or malformed data; callers must leave
/// the stored file untouched until an explicit clear.
pub enum RecentFilesDecode {
    /// Stored text decoded into a recent-file list.
    Supported(RecentFiles),
    /// Storage uses an unsupported version, platform envelope, or encoding.
    Unsupported,
}

/// One recent scene entry: one or more paths opened together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentEntry {
    paths: Vec<PathBuf>,
}

impl RecentEntry {
    #[must_use]
    fn from_paths(paths: &[PathBuf]) -> Option<Self> {
        let paths: Vec<PathBuf> = paths
            .iter()
            .filter(|path| !path.as_os_str().is_empty())
            .cloned()
            .collect();
        if paths.is_empty() {
            None
        } else {
            Some(Self { paths })
        }
    }

    /// Borrow paths in their scene order.
    #[must_use]
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// First stored path of the scene, if any.
    #[must_use]
    fn primary_path(&self) -> Option<&Path> {
        self.paths.first().map(PathBuf::as_path)
    }

    /// Primary file name plus an extra-path count for menus and Jump Lists.
    pub fn scene_title(&self) -> String {
        let primary = self.primary_path().map_or_else(
            || String::from("Scene"),
            |path| path_display_name(path).unwrap_or_else(|| path.display().to_string()),
        );
        let extra_count = self.paths.len().saturating_sub(1);
        if extra_count == 0 {
            primary
        } else {
            format!("{primary} +{extra_count}")
        }
    }

    /// One full path per line in scene order.
    pub fn hover_text(&self) -> String {
        self.paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Most-recent-first list of mesh files opened by the desktop app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFiles {
    entries: Vec<RecentEntry>,
    limit: usize,
}

impl RecentFiles {
    /// Empty list keeping at most `limit` entries; `limit` is clamped to at least one.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self {
            entries: Vec::new(),
            limit: limit.max(1),
        }
    }

    /// Decode legacy lines or the native v2 envelope. Unknown NUL-prefixed
    /// envelopes, future versions and malformed native payloads decode as
    /// `RecentFilesDecode::Unsupported`; legacy lines without a path are skipped.
    pub fn deserialize_storage(limit: usize, stored: &str) -> RecentFilesDecode {
        if stored.starts_with('\0') {
            let Some(payload) = stored.strip_prefix(NATIVE_V2_HEADER) else {
                return RecentFilesDecode::Unsupported;
            };
            return decode_native_v2(limit, payload)
                .map_or(RecentFilesDecode::Unsupported, RecentFilesDecode::Supported);
        }

        RecentFilesDecode::Supported(Self::deserialize_legacy(limit, stored))
    }

    fn deserialize_legacy(limit: usize, stored: &str) -> Self {
        let mut recent = Self::new(limit);
        for line in stored.lines() {
            if recent.entries.len() >= recent.limit {
                break;
            }
            let Some(entry) = decode_entry(line) else {
                continue;
            };
            if !recent.entries.iter().any(|existing| existing == &entry) {
                recent.entries.push(entry);
            }
        }
        recent
    }

    /// Move the group to the front, drop an identical group, truncate to the limit; empty
    /// paths are ignored.
    pub fn push_paths(&mut self, paths: &[PathBuf]) {
        let Some(entry) = RecentEntry::from_paths(paths) else {
            return;
        };

        self.entries.retain(|existing| existing != &entry);
        self.entries.insert(0, entry);
        self.entries.truncate(self.limit);
    }

    /// Remove every stored entry.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Stored entries in most-recent-first order.
    #[must_use]
    pub fn entries(&self) -> &[RecentEntry] {
        &self.entries
    }

    /// True when no entry is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Return the legacy line format when every path is valid Unicode, otherwise
    /// the NUL-prefixed v2 envelope. Only envelope encoding can fail.
    ///
    /// # Errors
    ///
    /// Returns the `serde_json` serialization error when the native v2 envelope
    /// cannot be encoded.
    pub fn serialize(&self) -> Result<String, serde_json::Error> {
        if self
            .entries
            .iter()
            .flat_map(RecentEntry::paths)
            .any(|path| path.to_str().is_none())
        {
            return self.serialize_native_v2();
        }

        Ok(self.serialize_legacy())
    }

    fn serialize_legacy(&self) -> String {
        let mut out = String::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let mut first = true;
            for path in entry.paths() {
                if !first {
                    out.push('\t');
                }
                out.push_str(&encode_path(path));
                first = false;
            }
        }
        out
    }

    fn serialize_native_v2(&self) -> Result<String, serde_json::Error> {
        // V2 uses a NUL-prefixed envelope no real path can contain. An older build
        // cannot restore these entries and may overwrite them on save.
        #[cfg(unix)]
        let envelope = NativeRecentFilesV2::UnixBytes {
            version: NATIVE_V2_VERSION,
            entries: self
                .entries
                .iter()
                .map(|entry| {
                    entry
                        .paths()
                        .iter()
                        .map(|path| {
                            use std::os::unix::ffi::OsStrExt;
                            path.as_os_str().as_bytes().to_vec()
                        })
                        .collect()
                })
                .collect(),
        };
        #[cfg(windows)]
        let envelope = NativeRecentFilesV2::WindowsUtf16Le {
            version: NATIVE_V2_VERSION,
            entries: self
                .entries
                .iter()
                .map(|entry| {
                    entry
                        .paths()
                        .iter()
                        .map(|path| {
                            use std::os::windows::ffi::OsStrExt;
                            path.as_os_str().encode_wide().collect()
                        })
                        .collect()
                })
                .collect(),
        };
        #[cfg(not(any(unix, windows)))]
        let envelope = NativeRecentFilesV2::OtherEncoded {
            version: NATIVE_V2_VERSION,
            entries: self
                .entries
                .iter()
                .map(|entry| {
                    entry
                        .paths()
                        .iter()
                        .map(|path| path.as_os_str().as_encoded_bytes().to_vec())
                        .collect()
                })
                .collect(),
        };

        let mut out = String::with_capacity(
            NATIVE_V2_HEADER.len() + self.entries.len() * ENTRY_CAPACITY_ESTIMATE_BYTES,
        );
        out.push_str(NATIVE_V2_HEADER);
        out.push_str(&serde_json::to_string(&envelope)?);
        Ok(out)
    }
}

fn decode_native_v2(limit: usize, payload: &str) -> Option<RecentFiles> {
    let envelope: NativeRecentFilesV2 = serde_json::from_str(payload).ok()?;
    match envelope {
        #[cfg(unix)]
        NativeRecentFilesV2::UnixBytes { version, entries } if version == NATIVE_V2_VERSION => {
            decode_native_groups(limit, entries, |units| {
                use std::os::unix::ffi::OsStringExt;
                Some(PathBuf::from(OsString::from_vec(units.to_vec())))
            })
        }
        #[cfg(windows)]
        NativeRecentFilesV2::WindowsUtf16Le { version, entries }
            if version == NATIVE_V2_VERSION =>
        {
            decode_native_groups(limit, entries, |units| {
                use std::os::windows::ffi::OsStringExt;
                Some(PathBuf::from(OsString::from_wide(units)))
            })
        }
        #[cfg(not(any(unix, windows)))]
        NativeRecentFilesV2::OtherEncoded { version, entries } if version == NATIVE_V2_VERSION => {
            decode_native_groups(limit, entries, |units| {
                Some(PathBuf::from(std::str::from_utf8(units).ok()?))
            })
        }
        _ => None,
    }
}

fn decode_native_groups<T: Default + PartialEq>(
    limit: usize,
    entries: Vec<Vec<Vec<T>>>,
    decode_path: impl Fn(&[T]) -> Option<PathBuf>,
) -> Option<RecentFiles> {
    if entries.is_empty() {
        return None;
    }

    let mut recent = RecentFiles::new(limit);
    for encoded_paths in entries {
        if encoded_paths.is_empty() {
            return None;
        }
        let mut paths = Vec::with_capacity(encoded_paths.len());
        for units in encoded_paths {
            if units.is_empty() || units.contains(&T::default()) {
                return None;
            }
            paths.push(decode_path(&units)?);
        }
        let entry = RecentEntry::from_paths(&paths)?;
        if recent.entries.len() < recent.limit
            && !recent.entries.iter().any(|existing| existing == &entry)
        {
            recent.entries.push(entry);
        }
    }
    Some(recent)
}

fn encode_path(path: &Path) -> String {
    let raw = path.as_os_str().to_string_lossy();
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            '\t' => out.push_str("%09"),
            _ => out.push(ch),
        }
    }
    out
}

fn decode_entry(line: &str) -> Option<RecentEntry> {
    let paths: Vec<PathBuf> = line.split('\t').filter_map(decode_path).collect();
    RecentEntry::from_paths(&paths)
}

fn decode_path(line: &str) -> Option<PathBuf> {
    if line.is_empty() {
        return None;
    }

    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }

        let Some(first) = chars.next() else {
            out.push('%');
            break;
        };
        let Some(second) = chars.next() else {
            out.push('%');
            out.push(first);
            break;
        };

        if let Some(decoded) = decode_escape(first, second) {
            out.push(decoded);
        } else {
            out.push('%');
            out.push(first);
            out.push(second);
        }
    }

    if out.is_empty() {
        None
    } else {
        Some(PathBuf::from(out))
    }
}

fn decode_escape(first: char, second: char) -> Option<char> {
    match (first, second) {
        ('2', ESCAPE_PERCENT_SECOND) => Some('%'),
        ('0', ESCAPE_TAB_SECOND) => Some('\t'),
        ('0', 'A' | 'a') => Some('\n'),
        ('0', 'D' | 'd') => Some('\r'),
        _ => None,
    }
}

/// Last non-empty path component, or `None` when the path has none.
pub fn path_display_name(path: &Path) -> Option<String> {
    path.display()
        .to_string()
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .map(ToOwned::to_owned)
}

#[cfg(test)]
mod tests;
