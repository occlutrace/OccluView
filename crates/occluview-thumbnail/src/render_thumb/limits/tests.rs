use super::*;

#[test]
fn oversize_errors_report_bytes_and_limit_without_a_record_offset() {
    let cases = [
        (
            input_too_large_error(MAX_THUMBNAIL_INPUT_BYTES + 1),
            MAX_THUMBNAIL_INPUT_BYTES as u64,
        ),
        (
            file_too_large_error(MAX_THUMBNAIL_FILE_BYTES + 1),
            MAX_THUMBNAIL_FILE_BYTES as u64,
        ),
    ];
    for (error, limit) in cases {
        match error {
            ThumbnailError::Format(FormatError::TooLarge {
                bytes,
                limit: reported,
            }) => {
                assert_eq!(bytes, limit + 1);
                assert_eq!(reported, limit);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
