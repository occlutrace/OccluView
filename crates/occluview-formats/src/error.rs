//! Format-error type shared by all readers.

use thiserror::Error;

/// Error type of every reader; messages go to the load-failure dialog.
#[derive(Debug, Error)]
pub enum FormatError {
    /// File does not begin with the bytes the format requires.
    #[error("not a {format} file: bad signature at offset {offset}")]
    BadSignature {
        /// Reader name for operator messages.
        format: &'static str,
        /// Byte offset of the failed signature check.
        offset: usize,
    },

    /// File ends before the length its contents require.
    #[error("truncated {format} file: expected {expected} bytes, got {got}")]
    Truncated {
        /// Reader name for operator messages.
        format: &'static str,
        /// Byte count the format declares or the reader needs.
        expected: usize,
        /// Byte count actually present.
        got: usize,
    },

    /// Bytes read as the format but break its rules.
    #[error("malformed {format} at offset {offset}: {reason}")]
    Malformed {
        /// Reader name for operator messages.
        format: &'static str,
        /// Byte offset of the offending record.
        offset: usize,
        /// Description of the broken rule.
        reason: String,
    },

    /// Archive entry path escapes the archive root.
    #[error("unsafe path in {format}: {path} attempts directory traversal")]
    UnsafePath {
        /// Reader name for operator messages.
        format: &'static str,
        /// Entry path as written in the archive.
        path: String,
    },

    /// File exceeds the byte limit this build reads.
    #[error("file is {bytes} bytes, larger than the {limit} byte limit this build reads")]
    TooLarge {
        /// File length in bytes.
        bytes: u64,
        /// Largest length the reader accepts, in bytes.
        limit: u64,
    },

    /// Estimated import memory exceeds the scene budget.
    #[error(
        "import needs an estimated {estimated_bytes} bytes, above the {limit} byte memory limit"
    )]
    MemoryBudgetExceeded {
        /// Projected retained memory, in bytes.
        estimated_bytes: u64,
        /// Budget cap in bytes.
        limit: u64,
    },

    /// No reader matches the file extension.
    #[error("unsupported format (extension={extension:?})")]
    Unsupported {
        /// Lowercase, without leading dot.
        extension: String,
    },

    /// Format was recognized but this build does not read it.
    #[error("{format} was recognized but not read: {reason}")]
    Deferred {
        /// Reader name for operator messages.
        format: &'static str,
        /// Why the format is skipped.
        reason: String,
    },

    /// Geometry validation error from the core crate.
    #[error(transparent)]
    Core(#[from] occluview_core::CoreError),

    /// Operating-system read failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests;
