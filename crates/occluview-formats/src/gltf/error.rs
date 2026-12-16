use crate::error::FormatError;

/// Build a malformed glTF error. The format tag is fixed and the offset is 0.
pub(super) fn malformed(reason: &str) -> FormatError {
    FormatError::Malformed {
        format: "glTF",
        offset: 0,
        reason: reason.to_string(),
    }
}
