//! ASCII OFF reader: header, counts, vertices, and triangulated faces.

use glam::Vec3;

use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::{add_face_workspace, bounded_capacity};
use crate::error::FormatError;
use crate::support::polygon::FaceTriangulator;

/// Read ASCII OFF bytes; any BOM is already stripped.
pub(super) fn read_ascii(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::Malformed {
        format: "OFF (ascii)",
        offset: 0,
        reason: "file is not valid UTF-8".to_string(),
    })?;
    let mut lines = text.lines();
    let (v_count, f_count, rest) = read_ascii_counts(bytes.len(), &mut lines)?;

    let mut builder = MeshBuilder::new()
        .with_name("OFF")
        .from_input_of(bytes.len());
    let mut lexer = Lexer::new(rest, lines, bytes.len());

    for _ in 0..v_count {
        let x = lexer.next_f32()?;
        let y = lexer.next_f32()?;
        let z = lexer.next_f32()?;
        let position = Vec3::new(x, y, z);
        builder.push_vertex(Vertex::at(position));
    }
    read_ascii_faces(&mut lexer, f_count, v_count, bytes.len(), &mut builder)?;

    match lexer.next_token() {
        Ok(_) => return Err(malformed_ascii("data remains after the declared elements")),
        Err(FormatError::Truncated { .. }) => {}
        Err(error) => return Err(error),
    }
    builder.build().map_err(FormatError::Core)
}

/// Vertex and face counts, plus whatever follows them on the same line.
fn read_ascii_counts<'a>(
    byte_len: usize,
    lines: &mut std::str::Lines<'a>,
) -> Result<(usize, usize, &'a str), FormatError> {
    let first = lines.next().unwrap_or_default();
    let keyword_tail = first
        .trim_start()
        .strip_prefix("OFF")
        .map(|rest| rest.trim().trim_start_matches("ST").trim())
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+'));
    let counts_line = match keyword_tail {
        Some(tail) => tail,
        None => lines
            .by_ref()
            .find(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
            .ok_or(FormatError::Truncated {
                format: "OFF (ascii)",
                expected: byte_len + 1,
                got: byte_len,
            })?,
    };
    let counts_line = counts_line.split('#').next().unwrap_or_default().trim();
    if !counts_line
        .trim_start()
        .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+')
    {
        return Err(malformed_ascii("counts line must start with a number"));
    }
    let mut rest = counts_line;
    let mut next_count = || {
        let text = rest.trim_start();
        let end = text.find(char::is_whitespace).unwrap_or(text.len());
        let (token, tail) = text.split_at(end);
        rest = tail;
        (!token.is_empty()).then_some(token)
    };
    let v_count: usize = next_count()
        .ok_or_else(|| malformed_ascii("vertex count missing"))?
        .parse()
        .map_err(|_| malformed_ascii("bad vertex count"))?;
    let f_count: usize = next_count()
        .ok_or_else(|| malformed_ascii("face count missing"))?
        .parse()
        .map_err(|_| malformed_ascii("bad face count"))?;
    if let Some(edge_count) = next_count() {
        let edge_count: i64 = edge_count
            .parse()
            .map_err(|_| malformed_ascii("bad edge count"))?;
        if edge_count > 0 {
            return Err(malformed_ascii(
                "edge records are not supported; expected an edge count of 0",
            ));
        }
    }
    Ok((v_count, f_count, rest))
}

fn read_ascii_faces(
    lexer: &mut Lexer<'_>,
    f_count: usize,
    v_count: usize,
    data_len: usize,
    builder: &mut MeshBuilder,
) -> Result<(), FormatError> {
    let mut triangulator = FaceTriangulator::default();
    for _ in 0..f_count {
        let n = lexer.next_u32()? as usize;
        if n < 3 {
            for k in 0..n {
                let idx = lexer.next_u32()?;
                super::validate_face_index(idx, k, v_count)?;
            }
            lexer.consume_face_color()?;
            continue;
        }
        let mut idxs: Vec<u32> = Vec::with_capacity(bounded_capacity::<u32>(n, data_len));
        for k in 0..n {
            let idx = lexer.next_u32()?;
            super::validate_face_index(idx, k, v_count)?;
            idxs.push(idx);
        }
        lexer.consume_face_color()?;
        triangulator.push_face(builder, &idxs, "OFF (ascii)", 0)?;
    }
    Ok(())
}

pub(super) fn triangulation_workspace_bytes(bytes: &[u8]) -> u64 {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 0;
    };
    let mut lines = text.lines();
    let Ok((v_count, f_count, rest)) = read_ascii_counts(bytes.len(), &mut lines) else {
        return 0;
    };
    let mut lexer = Lexer::new(rest, lines, bytes.len());
    for _ in 0..v_count {
        for _ in 0..3 {
            if lexer.next_token().is_err() {
                return 0;
            }
        }
    }
    let mut workspace = 0_u64;
    let mut points_capacity = 0_usize;
    let mut triangles_capacity = 0_usize;
    for _ in 0..f_count {
        let Ok(n_raw) = lexer.next_u32() else {
            break;
        };
        let corners = n_raw as usize;
        for _ in 0..corners {
            if lexer.next_token().is_err() {
                return workspace;
            }
        }
        if lexer.consume_face_color().is_err() {
            return workspace;
        }
        if corners < 3 {
            continue;
        }
        let index_initial = bounded_capacity::<u32>(corners, bytes.len());
        points_capacity =
            crate::support::memory::vec_capacity_to_hold::<Vec3>(points_capacity, corners);
        triangles_capacity = crate::support::memory::vec_capacity_from::<[usize; 3]>(
            triangles_capacity,
            corners.saturating_sub(2),
        );
        add_face_workspace(
            &mut workspace,
            corners,
            index_initial,
            points_capacity,
            triangles_capacity,
        );
    }
    workspace
}

struct Lexer<'a> {
    lines: std::str::Lines<'a>,
    tokens: std::str::SplitWhitespace<'a>,
    data_len: usize,
}

impl<'a> Lexer<'a> {
    fn new(first: &'a str, lines: std::str::Lines<'a>, data_len: usize) -> Self {
        Self {
            lines,
            tokens: first.split_whitespace(),
            data_len,
        }
    }

    fn next_f32(&mut self) -> Result<f32, FormatError> {
        let token = self.next_token()?;
        token
            .parse::<f32>()
            .map_err(|_| malformed_ascii("bad number"))
            .and_then(|value| crate::finite_coordinate(value, "OFF (ascii)", 0))
    }

    fn next_u32(&mut self) -> Result<u32, FormatError> {
        let token = self.next_token()?;
        token
            .parse::<u32>()
            .map_err(|_| malformed_ascii("bad vertex index"))
    }

    /// Consumes the optional face color tokens remaining on the current face line.
    fn consume_face_color(&mut self) -> Result<(), FormatError> {
        let mut components = 0_usize;
        for token in self.tokens.by_ref() {
            let value = token
                .parse::<f32>()
                .map_err(|_| malformed_ascii("bad face color"))?;
            if !value.is_finite() {
                return Err(malformed_ascii("bad face color"));
            }
            components += 1;
        }
        match components {
            0 | 1 | 3 | 4 => Ok(()),
            _ => Err(malformed_ascii("face color needs 1, 3, or 4 components")),
        }
    }

    fn next_token(&mut self) -> Result<&'a str, FormatError> {
        loop {
            if let Some(t) = self.tokens.next() {
                return Ok(t);
            }
            let line = self.lines.next().ok_or(FormatError::Truncated {
                format: "OFF (ascii)",
                expected: self.data_len + 1,
                got: self.data_len,
            })?;
            let content = line.split('#').next().unwrap_or_default().trim();
            if content.is_empty() {
                continue;
            }
            self.tokens = content.split_whitespace();
        }
    }
}

fn malformed_ascii(reason: &str) -> FormatError {
    FormatError::Malformed {
        format: "OFF (ascii)",
        offset: 0,
        reason: reason.to_string(),
    }
}
