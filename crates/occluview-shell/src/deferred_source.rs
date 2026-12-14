//! The stream or path staged by one shell activation, with a generation token.

use std::path::{Path, PathBuf};

/// Identity of one activation; a loader checks it before installing a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceToken(u64);

/// Source staged by one `IInitializeWith*` call.
///
/// Holds at most one pending stream or one path plus a generation that every
/// activation advances; a loader compares `SourceToken` with `is_current` before
/// installing a result.
#[derive(Debug)]
pub(crate) struct DeferredSource<S> {
    pending_stream: Option<S>,
    path: Option<PathBuf>,
    /// Format hint from `initialize_path`; a stream activation clears it.
    extension: Option<String>,
    generation: u64,
}

// Manual impl: `S` need not implement `Default`.
impl<S> Default for DeferredSource<S> {
    fn default() -> Self {
        Self {
            pending_stream: None,
            path: None,
            extension: None,
            generation: 0,
        }
    }
}

impl<S> DeferredSource<S> {
    fn advance_generation(&mut self) {
        // Wrapping avoids a debug-overflow panic.
        self.generation = self.generation.wrapping_add(1);
    }

    /// Stage a stream activation; returns the retired stream to release after the borrow.
    pub(crate) fn initialize_stream(&mut self, stream: S) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.replace(stream);
        self.path = None;
        self.extension = None;
        retired
    }

    /// Stage a path and extension, clear any pending stream, and return the retired stream
    /// to release after the borrow.
    pub(crate) fn initialize_path(&mut self, path: PathBuf, extension: Option<String>) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.take();
        self.path = Some(path);
        self.extension = extension;
        retired
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(crate) fn extension(&self) -> Option<&str> {
        self.extension.as_deref()
    }

    /// Identity of the current activation.
    pub(crate) fn token(&self) -> SourceToken {
        SourceToken(self.generation)
    }

    /// Whether `token` still identifies the current activation.
    pub(crate) fn is_current(&self, token: SourceToken) -> bool {
        self.generation == token.0
    }

    /// Take the staged stream with its extension and fencing token.
    pub(crate) fn take_pending_stream(&mut self) -> Option<(S, Option<String>, SourceToken)> {
        let stream = self.pending_stream.take()?;
        let extension = self.extension.clone();
        Some((stream, extension, self.token()))
    }

    /// Revoke the current activation, clear the path and stream, and return the retired
    /// stream to release after the borrow.
    pub(crate) fn clear_all(&mut self) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.take();
        self.path = None;
        self.extension = None;
        retired
    }

    #[cfg(test)]
    pub(crate) fn has_pending_stream(&self) -> bool {
        self.pending_stream.is_some()
    }
}

#[cfg(test)]
mod tests;
