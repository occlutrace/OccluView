//! ASCII STL reader; keywords are case-insensitive; a missing normal is passed as zero.

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::ESTIMATED_BYTES_PER_TRIANGLE;
use crate::error::FormatError;

/// Whether `bytes` starts with `solid` and its first 512 bytes hold no non-whitespace control
/// bytes.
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

/// Read an ASCII STL from `bytes`; no BOM is stripped and the bytes must start with `solid`.
///
/// # Errors
/// Fails for invalid UTF-8, a bad signature or token, no facets, an over-budget estimate, or a
/// mesh failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read an ASCII STL using `shading`.
///
/// # Errors
/// Same as [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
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
    let mut facets = 0_usize;
    for solid in solid_sections(text) {
        facets += read_solid(solid, &mut builder, data_len)?;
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

/// The `solid <name>` line, cut to its keyword, and the geometry after it. A name runs to the
/// end of its line and may hold `facet` or `endsolid`; a header that carries its geometry on
/// the same line stays whole.
fn split_solid_header(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text.find(['\r', '\n']).unwrap_or(text.len());
    let (header, body) = text.split_at(end);
    let mut words = header.split_ascii_whitespace();
    let keyword = words.next().unwrap_or_default();
    let words: Vec<&str> = words.collect();
    let inline = words.windows(2).any(|pair| {
        pair[0].eq_ignore_ascii_case("facet") && pair[1].eq_ignore_ascii_case("normal")
    }) || words
        .iter()
        .skip(1)
        .any(|word| word.eq_ignore_ascii_case("endsolid"));
    if inline {
        (header, body)
    } else {
        (keyword, body)
    }
}

fn read_solid(
    text: &str,
    builder: &mut MeshBuilder,
    data_len: usize,
) -> Result<usize, FormatError> {
    let (header, body) = split_solid_header(text);
    let mut tokens = header
        .split_ascii_whitespace()
        .chain(body.split_ascii_whitespace())
        .peekable();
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
            return Err(unexpected_keyword("facet or endsolid"));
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
    Ok(facets)
}

// Each solid header starts its own line.
fn solid_sections(text: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut start = 0;
    let mut line_start = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let opens = line
            .split_ascii_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("solid"));
        if opens && line_start > start {
            sections.push(&text[start..line_start]);
            start = line_start;
        }
        line_start += line.len();
    }
    sections.push(&text[start..]);
    sections
}

fn solid_section_count(text: &str) -> usize {
    let mut sections = 1_usize;
    let mut start = 0;
    let mut line_start = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let opens = line
            .split_ascii_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("solid"));
        if opens && line_start > start {
            sections = sections.saturating_add(1);
            start = line_start;
        }
        line_start += line.len();
    }
    sections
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
    let base = u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .saturating_add(
            u64::try_from(facets)
                .unwrap_or(u64::MAX)
                .saturating_mul(ESTIMATED_BYTES_PER_TRIANGLE),
        );
    let sections = solid_section_count(text);
    let table = crate::support::memory::vec_capacity_for_pushes::<&str>(sections)
        .saturating_mul(size_of::<&str>());
    Ok(base.saturating_add(u64::try_from(table).unwrap_or(u64::MAX)))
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
        Some(other) if other.eq_ignore_ascii_case(expected) => Ok(()),
        Some(_) => Err(unexpected_keyword(expected)),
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
            reason: "not a number".to_string(),
        })?;
        crate::finite_coordinate(value, "STL (ascii)", 0)
    };
    let x = parse(tokens)?;
    let y = parse(tokens)?;
    let z = parse(tokens)?;
    Ok(Vec3::new(x, y, z))
}

fn unexpected_keyword(expected: &str) -> FormatError {
    FormatError::Malformed {
        format: "STL (ascii)",
        offset: 0,
        reason: format!("expected {expected:?}"),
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
