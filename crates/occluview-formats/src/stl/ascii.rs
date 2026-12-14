//! ASCII STL reader; keywords are case-insensitive; a missing normal is passed as zero.

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::ESTIMATED_BYTES_PER_TRIANGLE;
use crate::error::FormatError;

/// Whether `bytes` starts with `solid`, followed by a space, newline, carriage return or tab,
/// and its first 512 bytes hold no control byte other than ASCII whitespace.
#[must_use]
pub fn looks_like_ascii(bytes: &[u8]) -> bool {
    let prefix_ok = bytes.len() >= 5 && bytes[..5].eq_ignore_ascii_case(b"solid");
    if !prefix_ok {
        return false;
    }
    let after = bytes.get(5);
    let sep_ok = matches!(after, Some(b' ' | b'\n' | b'\r' | b'\t'));
    if !sep_ok {
        return false;
    }
    let window = bytes.len().min(512);
    bytes[..window]
        .iter()
        .all(|&b| !b.is_ascii_control() || b.is_ascii_whitespace())
}

/// Read an ASCII STL from `bytes`; the bytes must start with `solid`, with no BOM stripped.
/// # Errors
/// Fails for invalid UTF-8, a bad signature or token, no facets, an over-budget estimate, or a mesh failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read an ASCII STL using `shading`; fails for the same reasons as [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

pub(super) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::Malformed {
        format: "STL (ascii)",
        offset: 0,
        reason: "file is not valid UTF-8".to_string(),
    })?;
    let data_len = bytes.len();

    let starts_solid = bytes
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"solid"));
    if !starts_solid {
        return Err(FormatError::BadSignature {
            format: "STL (ascii)",
            offset: 0,
        });
    }

    let mut builder = MeshBuilder::new()
        .with_name("STL")
        .from_input_of(bytes.len());
    let mut tokens = text.split_ascii_whitespace().peekable();
    let mut facets = 0_usize;

    expect_keyword(&mut tokens, "solid", data_len)?;
    while tokens.peek().is_some_and(|next| {
        !next.eq_ignore_ascii_case("facet") && !next.eq_ignore_ascii_case("endsolid")
    }) {
        tokens.next();
    }

    while let Some(&kw) = tokens.peek() {
        if kw.eq_ignore_ascii_case("endsolid") {
            break;
        }
        if !kw.eq_ignore_ascii_case("facet") {
            return Err(unexpected_keyword("facet or endsolid", kw));
        }
        tokens.next();
        let normal = if tokens
            .peek()
            .is_some_and(|t| t.eq_ignore_ascii_case("normal"))
        {
            tokens.next();
            read_vec3(&mut tokens, data_len)?
        } else {
            Vec3::ZERO
        };

        expect_keyword(&mut tokens, "outer", data_len)?;
        expect_keyword(&mut tokens, "loop", data_len)?;

        let mut verts = [Vec3::ZERO; 3];
        for v in &mut verts {
            expect_keyword(&mut tokens, "vertex", data_len)?;
            *v = read_vec3(&mut tokens, data_len)?;
        }

        expect_keyword(&mut tokens, "endloop", data_len)?;
        expect_keyword(&mut tokens, "endfacet", data_len)?;

        let a = builder.push_vertex(Vertex::at(verts[0]).with_normal(normal));
        let b = builder.push_vertex(Vertex::at(verts[1]).with_normal(normal));
        let c = builder.push_vertex(Vertex::at(verts[2]).with_normal(normal));
        builder.push_triangle(a, b, c);
        facets += 1;
    }

    if facets == 0 {
        return Err(FormatError::Malformed {
            format: "STL (ascii)",
            offset: 0,
            reason: "no facets parsed".to_string(),
        });
    }

    shading.build(builder).map_err(FormatError::Core)
}

pub(super) fn estimate_peak_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let text = std::str::from_utf8(bytes).map_err(|_| FormatError::Malformed {
        format: "STL (ascii)",
        offset: 0,
        reason: "file is not valid UTF-8".to_string(),
    })?;
    let facets = text
        .split_ascii_whitespace()
        .filter(|tag| tag.eq_ignore_ascii_case("facet"))
        .count();
    Ok(u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .saturating_add(
            u64::try_from(facets)
                .unwrap_or(u64::MAX)
                .saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE),
        ))
}

fn expect_keyword<'a, I>(
    tokens: &mut std::iter::Peekable<I>,
    expected: &str,
    data_len: usize,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    match tokens.next() {
        Some(kw) if kw.eq_ignore_ascii_case(expected) => Ok(()),
        Some(other) => Err(unexpected_keyword(expected, other)),
        None => Err(truncated(data_len)),
    }
}

fn read_vec3<'a, I>(
    tokens: &mut std::iter::Peekable<I>,
    data_len: usize,
) -> Result<Vec3, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let parse = |tokens: &mut std::iter::Peekable<I>| -> Result<f32, FormatError> {
        let tok = tokens.next().ok_or_else(|| truncated(data_len))?;
        let value = tok.parse::<f32>().map_err(|_| FormatError::Malformed {
            format: "STL (ascii)",
            offset: 0,
            reason: format!("not a number: {tok:?}"),
        })?;
        crate::finite_coordinate(value, "STL (ascii)", 0)
    };
    let x = parse(tokens)?;
    let y = parse(tokens)?;
    let z = parse(tokens)?;
    Ok(Vec3::new(x, y, z))
}

fn unexpected_keyword(expected: &str, got: &str) -> FormatError {
    FormatError::Malformed {
        format: "STL (ascii)",
        offset: 0,
        reason: format!("expected {expected:?}, got {got:?}"),
    }
}

fn truncated(data_len: usize) -> FormatError {
    FormatError::Truncated {
        format: "STL (ascii)",
        expected: data_len + 1,
        got: data_len,
    }
}

#[cfg(test)]
mod tests;
