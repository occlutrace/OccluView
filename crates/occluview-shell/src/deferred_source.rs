use std::path::{Path, PathBuf};

/// Identity of one activation of a [`DeferredSource`].
/// Every initialize/clear advances the generation; a loader captures this token
/// before an external call and checks it before installing any result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceToken(u64);

#[derive(Debug)]
pub(crate) struct DeferredSource<S> {
    pending_stream: Option<S>,
    path: Option<PathBuf>,
    extension: Option<String>,
    generation: u64,
}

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

    /// Stage a stream activation.
    ///
    /// Returns any older pending stream so the caller can drop the retired
    /// COM reference after its handler `RefCell` borrow has ended. A custom
    /// `IStream::Release` can reenter Initialize/Unload just like `Seek`,
    /// `Stat`, or `Read`.
    pub(crate) fn initialize_stream(&mut self, stream: S) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.replace(stream);
        self.path = None;
        self.extension = None;
        retired
    }

    /// Stage a path activation.
    ///
    /// Returns any older pending stream so the caller can drop the retired
    /// COM reference after its handler `RefCell` borrow has ended.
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

    /// Return the identity of the currently staged activation.
    pub(crate) fn token(&self) -> SourceToken {
        SourceToken(self.generation)
    }

    /// True while `token` still names the current activation.
    pub(crate) fn is_current(&self, token: SourceToken) -> bool {
        self.generation == token.0
    }

    /// Take the staged stream out of this source and return it with a clone of
    /// the current extension metadata.
    ///
    /// The caller can release the `RefCell` borrow immediately, call the
    /// external `IStream` methods without holding handler state borrowed, and
    /// use the returned token to fence the result before installing it.
    pub(crate) fn take_pending_stream(&mut self) -> Option<(S, Option<String>, SourceToken)> {
        let stream = self.pending_stream.take()?;
        // Clone so path and extension stay valid after a stream copy.
        let extension = self.extension.clone();
        Some((stream, extension, self.token()))
    }

    /// Revoke the current activation and return any pending stream.
    ///
    /// The caller owns the retired COM reference and must drop it after the
    /// handler `RefCell` borrow has ended.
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
