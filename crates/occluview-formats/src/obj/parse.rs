//! OBJ line parsers, one helper per directive, used by `super::read`.
//!
//! Each helper consumes a `split_ascii_whitespace` iterator and returns a typed
//! value or a `FormatError` with the source line number.

// OBJ indices arrive as `i64`, so narrowing casts are unavoidable here.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss
)]

use crate::error::FormatError;
use glam::Vec3;
use occluview_core::MeshBuilder;

/// Parse a `v` line. Returns the position and an optional RGB color.
///
/// Three extra tokens are read as color channels when all three are present;
/// channels may be integers `0..=255` or floats `0.0..=1.0`.
pub(super) fn vertex_line<'a, I>(
    tokens: &mut I,
    line_no: usize,
    raw: &str,
) -> Result<(Vec3, Option<[u8; 4]>), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let px = next_finite_coordinate(tokens, line_no, raw)?;
    let py = next_finite_coordinate(tokens, line_no, raw)?;
    let pz = next_finite_coordinate(tokens, line_no, raw)?;
    let pos = Vec3::new(px, py, pz);

    // Optional color: three more tokens (RGB). A 4th alpha, if present, is
    // ignored.
    let cr = tokens.next();
    let cg = tokens.next();
    let cb = tokens.next();
    let color = match (cr, cg, cb) {
        (Some(rk), Some(gk), Some(bk)) => {
            let r = parse_color_channel(rk, line_no, raw)?;
            let g = parse_color_channel(gk, line_no, raw)?;
            let b = parse_color_channel(bk, line_no, raw)?;
            Some([r, g, b, 255])
        }
        _ => None,
    };
    Ok((pos, color))
}

/// Parse a `vn` line.
pub(super) fn normal_line<'a, I>(
    tokens: &mut I,
    line_no: usize,
    raw: &str,
) -> Result<Vec3, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let nx = next_finite_coordinate(tokens, line_no, raw)?;
    let ny = next_finite_coordinate(tokens, line_no, raw)?;
    let nz = next_finite_coordinate(tokens, line_no, raw)?;
    Ok(Vec3::new(nx, ny, nz))
}

/// Parse a `vt` line. Returns `[u, v]`. A `vt` with only one component is
/// tolerated (v defaults to 0). Invalid entries are refused: dropping one
/// would change the indices of every texture coordinate declared after it.
pub(super) fn texcoord_line<'a, I>(
    tokens: &mut I,
    line_no: usize,
    raw: &str,
) -> Result<[f32; 2], FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let mut tokens = tokens.peekable();
    let u = next_finite_coordinate(&mut tokens, line_no, raw)?;
    // The v component is optional per the spec; default 0.
    let v = if tokens.peek().is_some() {
        next_finite_coordinate(&mut tokens, line_no, raw)?
    } else {
        0.0
    };
    Ok(crate::texture_coordinates::flip_vertical([u, v]))
}

/// Parsed-so-far mesh data, passed into `face_line` to resolve indices.
pub(super) struct MeshArrays<'a> {
    pub positions: &'a [Vec3],
    pub normals: &'a [Vec3],
    pub colors: &'a [[u8; 4]],
    pub texcoords: &'a [[f32; 2]],
}

/// Parse an `f` line. Fan-triangulates polygons with >3 corners. Each face
/// vertex may be `v`, `v/vt`, `v//vn`, or `v/vt/vn`.
///
/// # Errors
/// - [`FormatError::Malformed`] for an unparseable, zero, or too-negative
///   index, a reference with too many `/` components, or a face with fewer
///   than 3 corners.
/// - [`FormatError::Core`] (`IndexOutOfRange`) for a positive index at or
///   past the end of its array.
pub(super) fn face_line<'a, I>(
    tokens: &mut I,
    data: &MeshArrays<'_>,
    builder: &mut MeshBuilder,
    line_no: usize,
    raw: &str,
) -> Result<(), FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let positions = data.positions;
    let normals = data.normals;
    let colors = data.colors;
    let texcoords = data.texcoords;

    // Resolve every corner first, then fan-triangulate.
    let mut face_vertices: Vec<u32> = Vec::with_capacity(4);
    for tok in tokens {
        // A face vertex token may contain slashes: `v`, `v/vt`, `v//vn`, `v/vt/vn`.
        let mut parts = tok.split('/');
        let v_str = parts.next().unwrap_or("");
        let texcoord_idx_str = parts.next();
        let normal_idx_str = parts.next();
        if parts.next().is_some() {
            return Err(FormatError::Malformed {
                format: "OBJ",
                offset: line_no,
                reason: format!("too many components in face reference {tok:?}"),
            });
        }

        let v_idx = resolve_obj_index(v_str, positions.len(), line_no, raw)?;
        // Missing components are optional; present references must resolve.
        let normal = match normal_idx_str {
            Some(s) if !s.is_empty() => {
                Some(normals[resolve_obj_index(s, normals.len(), line_no, raw)?])
            }
            _ => None,
        };
        let uv = match texcoord_idx_str {
            Some(s) if !s.is_empty() => {
                Some(texcoords[resolve_obj_index(s, texcoords.len(), line_no, raw)?])
            }
            _ => None,
        };

        let pos = positions[v_idx];
        let color = colors.get(v_idx).copied().unwrap_or([255, 255, 255, 255]);
        let mut v = occluview_core::Vertex::at(pos);
        if let Some(n) = normal {
            v = v.with_normal(n);
        }
        if color != [255, 255, 255, 255] {
            v = v.with_color(color);
        }
        if let Some(uv) = uv {
            builder.mark_texture_coordinates();
            v = v.with_uv(uv);
        }
        let h = builder.push_vertex(v);
        face_vertices.push(h);
    }

    if face_vertices.len() < 3 {
        return Err(FormatError::Malformed {
            format: "OBJ",
            offset: line_no,
            reason: format!("face with < 3 vertices: {raw:?}"),
        });
    }

    // Fan triangulate: (v0, vi, vi+1).
    let f0 = face_vertices[0];
    for window in face_vertices[1..].windows(2) {
        builder.push_triangle(f0, window[0], window[1]);
    }
    Ok(())
}

/// Resolve a single OBJ index string (1-based positive, or negative relative)
/// into a 0-based index into `len`-sized array. Empty string is an error.
fn resolve_obj_index(s: &str, len: usize, line_no: usize, raw: &str) -> Result<usize, FormatError> {
    let n: i64 = s.parse().map_err(|_| FormatError::Malformed {
        format: "OBJ",
        offset: line_no,
        reason: format!("bad index {s:?} in: {raw:?}"),
    })?;
    let idx = match n.cmp(&0) {
        std::cmp::Ordering::Greater => (n - 1) as usize,
        std::cmp::Ordering::Less => {
            // Negative = relative to current end of vertex list.
            len.checked_sub(n.unsigned_abs() as usize)
                .ok_or_else(|| FormatError::Malformed {
                    format: "OBJ",
                    offset: line_no,
                    reason: format!("negative index {n} underflows (len={len}): {raw:?}"),
                })?
        }
        std::cmp::Ordering::Equal => {
            return Err(FormatError::Malformed {
                format: "OBJ",
                offset: line_no,
                reason: format!("zero is not a valid OBJ index: {raw:?}"),
            });
        }
    };
    if idx >= len {
        return Err(FormatError::Core(
            occluview_core::CoreError::IndexOutOfRange {
                at_index: line_no,
                value: idx as u32,
                vertex_count: len as u32,
            },
        ));
    }
    Ok(idx)
}

fn next_finite_coordinate<'a, I>(tokens: &mut I, line_no: usize, raw: &str) -> Result<f32, FormatError>
where
    I: Iterator<Item = &'a str>,
{
    let tok = tokens.next().ok_or_else(|| FormatError::Malformed {
        format: "OBJ",
        offset: line_no,
        reason: format!("missing number in: {raw:?}"),
    })?;
    let value = tok.parse::<f32>().map_err(|_| FormatError::Malformed {
        format: "OBJ",
        offset: line_no,
        reason: format!("bad number {tok:?} in: {raw:?}"),
    })?;
    crate::finite_coordinate(value, "OBJ", line_no)
}

fn parse_color_channel(s: &str, line_no: usize, raw: &str) -> Result<u8, FormatError> {
    // Two conventions: integer 0..=255, or float 0..=1 scaled to 0..=255.
    // An integer token wins; otherwise the token is parsed as a float.
    if let Ok(v) = s.parse::<i32>() {
        return Ok(v.clamp(0, 255) as u8);
    }
    if let Ok(f) = s.parse::<f32>() {
        let f = crate::finite_coordinate(f, "OBJ", line_no)?;
        // Any float outside 0.0..=1.0 clamps.
        return Ok((f.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    Err(FormatError::Malformed {
        format: "OBJ",
        offset: line_no,
        reason: format!("bad color channel {s:?} in: {raw:?}"),
    })
}

#[cfg(test)]
mod tests;
