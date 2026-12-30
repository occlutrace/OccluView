//! Stream or path staged by one shell activation, with a generation token.

use std::path::{Path, PathBuf};

/// Activation generation; a token matches only the activation that issued it.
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

    pub(crate) fn initialize_stream(&mut self, stream: S) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.replace(stream);
        self.path = None;
        self.extension = None;
        retired
    }

    pub(crate) fn initialize_path(
        &mut self,
        path: PathBuf,
        extension: Option<String>,
    ) -> Option<S> {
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

    pub(crate) fn token(&self) -> SourceToken {
        SourceToken(self.generation)
    }

    pub(crate) fn is_current(&self, token: SourceToken) -> bool {
        self.generation == token.0
    }

    pub(crate) fn take_pending_stream(&mut self) -> Option<(S, Option<String>, SourceToken)> {
        let stream = self.pending_stream.take()?;
        let extension = self.extension.clone();
        Some((stream, extension, self.token()))
    }

    #[cfg(any(windows, test))]
    #[must_use = "a stale stream is released after the source borrow ends"]
    pub(crate) fn restore_pending_stream(&mut self, stream: S, token: SourceToken) -> Option<S> {
        if !self.is_current(token) {
            return Some(stream);
        }
        self.pending_stream = Some(stream);
        None
    }

    /// Pass on what became of loading a stream taken with `token`; a failure stages the stream
    /// again, so the next attempt reads it from the start. A stream that is no longer needed
    /// comes back to the caller, because releasing it can reenter the handler.
    #[cfg(any(windows, test))]
    pub(crate) fn keep_unless_loaded<T, E>(
        &mut self,
        stream: S,
        token: SourceToken,
        loaded: Result<T, E>,
    ) -> (Result<T, E>, Option<S>) {
        let released = if loaded.is_err() {
            self.restore_pending_stream(stream, token)
        } else {
            Some(stream)
        };
        (loaded, released)
    }

    pub(crate) fn clear_all(&mut self) -> Option<S> {
        self.advance_generation();
        let retired = self.pending_stream.take();
        self.path = None;
        self.extension = None;
        retired
    }

    #[cfg(test)]
    fn has_pending_stream(&self) -> bool {
        self.pending_stream.is_some()
    }
}

#[cfg(test)]
mod tests;
