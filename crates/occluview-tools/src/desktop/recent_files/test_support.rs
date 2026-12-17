//! Test-only helpers on the production `RecentFiles` type.

use std::path::PathBuf;

use super::RecentFiles;

impl RecentFiles {
    /// Push one path through the production grouping rules.
    pub fn push<P: Into<PathBuf>>(&mut self, path: P) {
        self.push_paths(&[path.into()]);
    }
}
