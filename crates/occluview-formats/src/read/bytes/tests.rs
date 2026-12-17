use std::io::{Cursor, ErrorKind};

use super::read_bounded_file_bytes;
use crate::error::FormatError;

#[test]
fn a_short_read_is_an_unexpected_eof() {
    let mut reader = Cursor::new(b"ab".to_vec());
    let error = read_bounded_file_bytes(&mut reader, 3, 8).expect_err("short source");
    assert!(matches!(error, FormatError::Io(error) if error.kind() == ErrorKind::UnexpectedEof));
}

#[test]
fn reading_past_the_cap_returns_too_large_at_the_extra_byte() {
    let mut reader = Cursor::new(b"123456".to_vec());
    let error = read_bounded_file_bytes(&mut reader, 5, 5).expect_err("over-cap source");
    assert!(matches!(
        error,
        FormatError::TooLarge { bytes: 6, limit: 5 }
    ));
}

#[test]
fn a_source_longer_than_its_opened_length_is_interrupted() {
    let mut reader = Cursor::new(b"abc".to_vec());
    let error = read_bounded_file_bytes(&mut reader, 2, 8).expect_err("grown source");
    assert!(matches!(
        error,
        FormatError::Io(error) if error.kind() == ErrorKind::Interrupted
    ));
}

#[test]
fn a_reported_length_too_large_to_allocate_is_an_io_error() {
    let reported = u64::try_from(usize::MAX).expect("usize fits in u64");
    let mut reader = Cursor::new(Vec::new());
    let error = read_bounded_file_bytes(&mut reader, reported, u64::MAX)
        .expect_err("an empty source cannot fill the reported length");
    assert!(
        matches!(error, FormatError::Io(_)),
        "an unallocatable reported length must be an error, not a panic: {error:?}"
    );
}
