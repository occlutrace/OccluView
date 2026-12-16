//! Small formatting helpers for report and diagnostic strings.

use std::fmt::{self, Write as _};

/// Append formatted arguments without a trailing newline; writing to a `String` cannot fail.
pub fn push_text(out: &mut String, args: fmt::Arguments<'_>) {
    out.write_fmt(args).unwrap_or(());
}

/// Append one formatted line; writing to a `String` cannot fail.
pub fn push_line(out: &mut String, args: fmt::Arguments<'_>) {
    push_text(out, args);
    out.push('\n');
}
