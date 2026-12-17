//! Decodes PLY base64 payloads with required padding and canonical tail bits.
//! ASCII whitespace is skipped; malformed or non-canonical input returns None.

#![expect(
    clippy::cast_possible_truncation,
    reason = "shifted bytes are masked to their low eight bits before narrowing"
)]

/// Decode standard base64; padding is required, ASCII whitespace is skipped, and malformed or
/// non-canonical input returns `None`.
pub(super) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut accumulator = 0u32;
    let mut sextets = 0u32;
    let mut padding = 0u32;
    for byte in text.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        accumulator = (accumulator << 6) | u32::from(value);
        sextets += 1;
        if sextets == 4 {
            out.push((accumulator >> 16) as u8);
            out.push((accumulator >> 8) as u8);
            out.push(accumulator as u8);
            accumulator = 0;
            sextets = 0;
        }
    }
    match (sextets, padding) {
        (0, 0) => Some(out),
        (2, 2) if accumulator.trailing_zeros() >= 4 => {
            out.push((accumulator >> 4) as u8);
            Some(out)
        }
        (3, 1) if accumulator.trailing_zeros() >= 2 => {
            out.push((accumulator >> 10) as u8);
            out.push((accumulator >> 2) as u8);
            Some(out)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
