//! ASCII STL reader. Keywords are case-insensitive. Tokens between `solid` and the
//! first `facet` form its optional name. An unexpected token inside a facet is
//! malformed. Parsing stops at `endsolid` or end of file; a missing `endsolid` is
//! tolerated and the tokens after it are not inspected.
//!
//! ```text
//! solid <optional name>
//!   facet [normal nx ny nz]
//!     outer loop
//!       vertex x y z   (three per facet)
//!     endloop
//!   endfacet
//! endsolid [<optional name>]
//! ```
//! A facet without a `normal` line uses the zero normal; reconstructed shading fills one in.

use super::ESTIMATED_BYTES_PER_TRIANGLE;
use crate::error::FormatError;
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

/// Whether `bytes` starts with `solid` followed by a space, newline, carriage
/// return, or tab, and its first 512 bytes contain no ASCII control byte other
/// than ASCII whitespace. A binary STL may carry the `solid` prefix.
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

/// Read an ASCII STL from `bytes`; a bad signature or token sequence returns
/// [`FormatError`].
///
/// # Errors
/// Returns `Err` for invalid UTF-8, a missing `solid` signature, a missing or
/// unexpected token, no facets, an over-budget estimate, or a mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read an ASCII STL using the requested normal shading policy.
///
/// # Errors
/// Returns `Err` for the same reasons as [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(estimate_peak_bytes(bytes)?)?;
    read_admitted(bytes, shading)
}

/// Read an ASCII STL whose memory estimate the caller has already checked.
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

/// Peak bytes for an ASCII import: source bytes plus one per-triangle estimate per
/// `facet` token; invalid UTF-8 is malformed.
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
mod tests {
    use super::*;

    #[test]
    fn memory_estimate_accounts_for_facets_on_the_same_line() {
        let single_line = SINGLE_FACET
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(
            read(single_line.as_bytes())
                .expect("one-line STL")
                .triangle_count(),
            1
        );
        let multiline_geometry = estimate_peak_bytes(SINGLE_FACET.as_bytes()).expect("estimate")
            - SINGLE_FACET.len() as u64;
        let single_line_geometry = estimate_peak_bytes(single_line.as_bytes()).expect("estimate")
            - single_line.len() as u64;
        assert_eq!(single_line_geometry, multiline_geometry);
    }

    #[test]
    fn reads_solid_names_containing_spaces() {
        let text = SINGLE_FACET.replace("solid example", "solid upper jaw archive");
        assert_eq!(
            read(text.as_bytes())
                .expect("multiword solid name")
                .triangle_count(),
            1
        );
    }

    #[test]
    fn reads_a_solid_name_with_utf8_text() {
        let text = SINGLE_FACET.replace("example", "Oberkiefer ä");
        assert_eq!(
            crate::stl::read(text.as_bytes())
                .expect("UTF-8 solid name")
                .triangle_count(),
            1
        );
    }

    const SINGLE_FACET: &str = "solid example
  facet normal 0 0 1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
endsolid example\n";

    #[test]
    fn looks_like_ascii_detects_text() {
        assert!(looks_like_ascii(SINGLE_FACET.as_bytes()));
    }

    #[test]
    fn looks_like_ascii_rejects_binary_with_solid_prefix() {
        let mut bytes = vec![0u8; 200];
        bytes[..5].copy_from_slice(b"solid");
        bytes[5] = b' ';
        bytes[84] = 0xFF;
        bytes[85] = 0x00;
        bytes[86] = 0x80;
        bytes[87] = 0x3F;
        assert!(!looks_like_ascii(&bytes));
    }

    #[test]
    fn reads_a_single_facet() {
        let mesh = read(SINGLE_FACET.as_bytes()).expect("valid ASCII STL");
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.vertices().len(), 3);
        assert_eq!(mesh.vertices()[1].position, [1.0, 0.0, 0.0]);
        for v in mesh.vertices() {
            assert_eq!(v.normal, [0.0, 0.0, 1.0]);
        }
    }

    #[test]
    fn rejects_non_utf8() {
        let mut bytes = SINGLE_FACET.as_bytes().to_vec();
        bytes[20] = 0xFF;
        assert!(read(&bytes).is_err());
    }

    #[test]
    fn rejects_a_multibyte_character_in_the_signature_without_panicking() {
        let error = read("soliя\n".as_bytes()).expect_err("invalid STL signature");
        assert!(matches!(error, FormatError::BadSignature { .. }));
    }

    #[test]
    fn tolerates_missing_endsolid() {
        let no_end = "solid x
  facet normal 0 1 0
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 0 1
    endloop
  endfacet\n";
        let mesh = read(no_end.as_bytes()).expect("missing endsolid is tolerated");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn a_truncated_facet_reports_the_file_length() {
        let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n";
        let error = read(text.as_bytes()).expect_err("a facet missing two vertices");
        assert!(matches!(
            error,
            FormatError::Truncated { expected, got, .. } if got == text.len() && expected == got + 1
        ));
    }

    #[test]
    fn errors_on_empty_facets() {
        assert!(read(b"solid\nendsolid\n").is_err());
    }

    #[test]
    fn case_insensitive_keywords() {
        let upper = "SOLID x
  FACET NORMAL 0 0 1
    OUTER LOOP
      VERTEX 0 0 0
      VERTEX 1 0 0
      VERTEX 0 1 0
    ENDLOOP
  ENDFACET
ENDSOLID\n";
        let mesh = read(upper.as_bytes()).expect("case-insensitive parse");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn a_facet_without_a_normal_line_gets_a_reconstructed_normal() {
        let text = "solid x
  facet
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
endsolid x\n";
        let mesh = read(text.as_bytes()).expect("a facet without a normal line");
        assert_eq!(mesh.triangle_count(), 1);
        for vertex in mesh.vertices() {
            assert_eq!(vertex.normal, [0.0, 0.0, 1.0]);
        }
    }
}
