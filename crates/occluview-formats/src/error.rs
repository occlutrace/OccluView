//! Format-error type shared by all readers.

use thiserror::Error;

/// Error type of every reader; messages go to the load-failure dialog.
#[derive(Debug, Error)]
pub enum FormatError {
    /// File does not begin with the bytes the format requires.
    #[error("not a {format} file: bad signature at offset {offset}")]
    BadSignature {
        /// Reader name as shown in operator messages.
        format: &'static str,
        /// Byte offset where the signature check failed.
        offset: usize,
    },

    /// File ends before the length its contents require.
    #[error("truncated {format} file: expected {expected} bytes, got {got}")]
    Truncated {
        /// Reader name as shown in operator messages.
        format: &'static str,
        /// Byte count the format declares or the reader needs.
        expected: usize,
        /// Byte count actually present.
        got: usize,
    },

    /// Bytes read as the format but break its rules.
    #[error("malformed {format} at offset {offset}: {reason}")]
    Malformed {
        /// Reader name as shown in operator messages.
        format: &'static str,
        /// Byte offset of the offending record.
        offset: usize,
        /// Description of the broken rule.
        reason: String,
    },

    /// Archive entry path escapes the archive root.
    #[error("unsafe path in {format}: {path} attempts directory traversal")]
    UnsafePath {
        /// Reader name as shown in operator messages.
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
        /// Reader name as shown in operator messages.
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
mod error_contract {
    use super::*;

    fn variant_name(error: &FormatError) -> &'static str {
        match error {
            FormatError::BadSignature { .. } => "BadSignature",
            FormatError::Truncated { .. } => "Truncated",
            FormatError::Malformed { .. } => "Malformed",
            FormatError::UnsafePath { .. } => "UnsafePath",
            FormatError::TooLarge { .. } => "TooLarge",
            FormatError::MemoryBudgetExceeded { .. } => "MemoryBudgetExceeded",
            FormatError::Unsupported { .. } => "Unsupported",
            FormatError::Deferred { .. } => "Deferred",
            FormatError::Core(_) => "Core",
            FormatError::Io(_) => "Io",
        }
    }

    #[test]
    fn every_format_error_variant_renders_an_operator_message() {
        let cause = occluview_core::CoreError::Geometry("a triangle is degenerate".to_string());
        let variants = [
            FormatError::BadSignature {
                format: "STL",
                offset: 0,
            },
            FormatError::Truncated {
                format: "STL",
                expected: 84,
                got: 12,
            },
            FormatError::Malformed {
                format: "PLY",
                offset: 4,
                reason: "vertex count is negative".to_string(),
            },
            FormatError::UnsafePath {
                format: "3MF",
                path: "../outside".to_string(),
            },
            FormatError::TooLarge {
                bytes: 2_147_483_648,
                limit: 1_073_741_824,
            },
            FormatError::MemoryBudgetExceeded {
                estimated_bytes: 2_147_483_648,
                limit: 1_073_741_824,
            },
            FormatError::Unsupported {
                extension: "xyz".to_string(),
            },
            FormatError::Deferred {
                format: "3MF",
                reason: "this build has no 3MF reader".to_string(),
            },
            FormatError::Core(cause),
            FormatError::Io(std::io::Error::other("the source closed early")),
        ];
        for variant in &variants {
            assert!(!variant_name(variant).is_empty());
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
}
