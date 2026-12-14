//! ASCII OFF reader: `OFF` header, counts, `x y z` vertices, and n-gon faces.
//! Faces with fewer than three corners are skipped; larger faces are
//! fan-triangulated.

use super::bounded_capacity;
use crate::error::FormatError;
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

pub(super) fn read_ascii(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::Malformed {
        format: "OFF (ascii)",
        offset: 0,
        reason: "file is not valid UTF-8".to_string(),
    })?;
    let mut lines = text.lines();
    // Counts may follow the keyword or sit on the next line.
    let first = lines.next().unwrap_or_default();
    // A `ST` marker between `OFF` and the counts is skipped.
    let keyword_tail = first
        .trim_start()
        .strip_prefix("OFF")
        .map(|rest| rest.trim().trim_start_matches("ST").trim())
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+'));
    let counts_line = match keyword_tail {
        Some(tail) => tail.to_string(),
        None => lines
            .by_ref()
            .find(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
            .ok_or(FormatError::Truncated {
                format: "OFF (ascii)",
                expected: 0,
                got: 0,
            })?
            .to_string(),
    };
    if !counts_line
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+')
    {
        return Err(malformed_ascii("counts line must start with a number"));
    }
    let mut counts = counts_line.split_whitespace();
    let v_count: usize = counts
        .next()
        .ok_or_else(|| malformed_ascii("vertex count missing"))?
        .parse()
        .map_err(|_| malformed_ascii("bad vertex count"))?;
    let f_count: usize = counts
        .next()
        .ok_or_else(|| malformed_ascii("face count missing"))?
        .parse()
        .map_err(|_| malformed_ascii("bad face count"))?;
    if let Some(edge_count) = counts.next() {
        let _: usize = edge_count
            .parse()
            .map_err(|_| malformed_ascii("bad edge count"))?;
    }

    let mut builder = MeshBuilder::new()
        .with_name("OFF")
        .from_input_of(bytes.len());
    let mut lexer = Lexer::new(lines);

    for _ in 0..v_count {
        let x = lexer.next_f32()?;
        let y = lexer.next_f32()?;
        let z = lexer.next_f32()?;
        builder.push_vertex(Vertex::at(Vec3::new(x, y, z)));
    }

    for _ in 0..f_count {
        let n = lexer.next_u32()? as usize;
        if n < 3 {
            for _ in 0..n {
                let _ = lexer.next_u32()?;
            }
            continue;
        }
        // The token stream has no byte position, so the whole input bounds the reservation.
        let mut idxs: Vec<u32> = Vec::with_capacity(bounded_capacity::<u32>(n, bytes.len()));
        for k in 0..n {
            let idx = lexer.next_u32()?;
            if idx as usize >= v_count {
                return Err(FormatError::Core(
                    occluview_core::CoreError::IndexOutOfRange {
                        at_index: k,
                        value: idx,
                        vertex_count: v_count as u32,
                    },
                ));
            }
            idxs.push(idx);
        }
        let f0 = idxs[0];
        for w in idxs[1..].windows(2) {
            builder.push_triangle(f0, w[0], w[1]);
        }
    }

    match lexer.next_token() {
        Ok(_) => return Err(malformed_ascii("data remains after the declared elements")),
        Err(FormatError::Truncated { .. }) => {}
        Err(error) => return Err(error),
    }
    builder.build().map_err(FormatError::Core)
}

/// Whitespace-split token stream; skips comments and blank lines.
struct Lexer<'a> {
    lines: std::str::Lines<'a>,
    tokens: std::str::SplitWhitespace<'a>,
}

impl<'a> Lexer<'a> {
    fn new(lines: std::str::Lines<'a>) -> Self {
        Self {
            lines,
            tokens: "".split_whitespace(),
        }
    }

    fn next_f32(&mut self) -> Result<f32, FormatError> {
        let token = self.next_token()?;
        token
            .parse::<f32>()
            .map_err(|_| malformed_ascii(&format!("bad number {token:?}")))
            .and_then(|value| crate::finite_coordinate(value, "OFF (ascii)", 0))
    }

    fn next_u32(&mut self) -> Result<u32, FormatError> {
        let token = self.next_token()?;
        token
            .parse::<u32>()
            .map_err(|_| malformed_ascii(&format!("bad vertex index {token:?}")))
    }

    fn next_token(&mut self) -> Result<&'a str, FormatError> {
        loop {
            if let Some(t) = self.tokens.next() {
                return Ok(t);
            }
            // End of input; the token stream does not measure a byte position, so
            // both counts stay 0 (also at the counts line, line 30).
            let line = self.lines.next().ok_or(FormatError::Truncated {
                format: "OFF (ascii)",
                expected: 0,
                got: 0,
            })?;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            self.tokens = trimmed.split_whitespace();
        }
    }
}

fn malformed_ascii(reason: &str) -> FormatError {
    FormatError::Malformed {
        format: "OFF",
        offset: 0,
        reason: reason.to_string(),
    }
}
