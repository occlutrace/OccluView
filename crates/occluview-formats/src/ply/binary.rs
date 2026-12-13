//! PLY binary data reader (little- and big-endian).
//!
//! Integer indices go through `u32::try_from`; PLY scalars are narrowed to
//! `f32` and colors are clamped to `u8`, and the one float-to-integer cast is
//! range-checked first, which is why the cast lints are allowed module-wide.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
//!
//! The vertex and face logic is the same as [`super::ascii`], reading packed
//! records instead of text. Endianness comes from the header `format` line, so
//! a big-endian file reads correctly on a little-endian host.

use super::plan::FieldPlan;
use super::header::{Element, ParsedHeader, Property, ScalarType};
use super::FaceTexCoords;
use crate::error::FormatError;
use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

/// Read a little-endian binary PLY.
///
/// # Errors
/// Returns [`FormatError::Truncated`] if the data section ends mid-record,
/// [`FormatError::Malformed`] for a structurally invalid element or property,
/// or [`FormatError::Core`] if the mesh cannot be built.
pub fn read_le(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_le_shaded(parsed, crate::MeshShading::Reconstructed)
}

/// As [`read_le`], choosing how vertex normals are produced.
///
/// # Errors
/// See [`read_le`].
pub fn read_le_shaded(
    parsed: &ParsedHeader<'_>,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    read_endian(parsed, Endian::Little, shading)
}

/// Read a big-endian binary PLY.
///
/// # Errors
/// Same as [`read_le`].
pub fn read_be(parsed: &ParsedHeader<'_>) -> Result<Mesh, FormatError> {
    read_be_shaded(parsed, crate::MeshShading::Reconstructed)
}

/// As [`read_be`], choosing how vertex normals are produced.
///
/// # Errors
/// See [`read_le`].
pub fn read_be_shaded(
    parsed: &ParsedHeader<'_>,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    read_endian(parsed, Endian::Big, shading)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Endian {
    Little,
    Big,
}

/// Cursor over the data section, tracking position and endianness.
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    endian: Endian,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], endian: Endian) -> Self {
        Self {
            bytes,
            pos: 0,
            endian,
        }
    }

    fn take(&mut self, n: usize, ctx: &str) -> Result<&'a [u8], FormatError> {
        if self.pos + n > self.bytes.len() {
            return Err(FormatError::Truncated {
                format: "PLY (binary)",
                expected: self.pos + n,
                got: self.bytes.len(),
            });
        }
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        let _ = ctx;
        Ok(slice)
    }

    fn read_scalar(&mut self, ty: ScalarType) -> Result<ScalarValue, FormatError> {
        // `take_array<N>` reads exactly N bytes and returns a fixed-size array,
        // so the rest of this function is panic-free and `unwrap`-free.
        Ok(match ty {
            // One byte: endianness does not apply.
            ScalarType::Char => {
                ScalarValue::Int(i64::from(i8::from_ne_bytes([self.take_byte()?])))
            }
            ScalarType::Uchar => ScalarValue::Int(i64::from(self.take_byte()?)),
            ScalarType::Short => {
                let a = self.take_array::<2>()?;
                ScalarValue::Int(i64::from(self.endian.read_i16(a)))
            }
            ScalarType::Ushort => {
                let a = self.take_array::<2>()?;
                ScalarValue::Int(i64::from(self.endian.read_u16(a)))
            }
            ScalarType::Int => {
                let a = self.take_array::<4>()?;
                ScalarValue::Int(i64::from(self.endian.read_i32(a)))
            }
            ScalarType::Uint => {
                let a = self.take_array::<4>()?;
                ScalarValue::Int(i64::from(self.endian.read_u32(a)))
            }
            ScalarType::Float => {
                let a = self.take_array::<4>()?;
                ScalarValue::Float(crate::finite_coordinate(
                    self.endian.read_f32(a),
                    "PLY (binary)",
                    self.pos - 4,
                )?)
            }
            // PLY `double` is narrowed to f32; values outside f32 range fail
            // `finite_coordinate`.
            ScalarType::Double => {
                let a = self.take_array::<8>()?;
                ScalarValue::Float(crate::finite_coordinate(
                    self.endian.read_f64(a) as f32,
                    "PLY (binary)",
                    self.pos - 8,
                )?)
            }
        })
    }

    /// Read exactly one byte.
    fn take_byte(&mut self) -> Result<u8, FormatError> {
        Ok(*self
            .take(1, "byte")?
            .first()
            .ok_or(FormatError::Malformed {
                format: "PLY (binary)",
                offset: self.pos,
                reason: "expected 1 byte, got 0".to_string(),
            })?)
    }

    /// Read exactly N bytes as a fixed-size array.
    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], FormatError> {
        self.take(N, "array")?
            .try_into()
            .map_err(|_| FormatError::Malformed {
                format: "PLY (binary)",
                offset: self.pos,
                reason: format!("expected {N} bytes"),
            })
    }
}

impl Endian {
    fn read_i16(self, a: [u8; 2]) -> i16 {
        match self {
            Endian::Little => i16::from_le_bytes(a),
            Endian::Big => i16::from_be_bytes(a),
        }
    }
    fn read_u16(self, a: [u8; 2]) -> u16 {
        match self {
            Endian::Little => u16::from_le_bytes(a),
            Endian::Big => u16::from_be_bytes(a),
        }
    }
    fn read_i32(self, a: [u8; 4]) -> i32 {
        match self {
            Endian::Little => i32::from_le_bytes(a),
            Endian::Big => i32::from_be_bytes(a),
        }
    }
    fn read_u32(self, a: [u8; 4]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes(a),
            Endian::Big => u32::from_be_bytes(a),
        }
    }
    fn read_f32(self, a: [u8; 4]) -> f32 {
        match self {
            Endian::Little => f32::from_le_bytes(a),
            Endian::Big => f32::from_be_bytes(a),
        }
    }
    fn read_f64(self, a: [u8; 8]) -> f64 {
        match self {
            Endian::Little => f64::from_le_bytes(a),
            Endian::Big => f64::from_be_bytes(a),
        }
    }
}

/// A scalar tagged integer or float, so colors (integers) and positions
/// (floats) can be routed without re-reading the declared type.
#[derive(Clone, Copy, Debug)]
enum ScalarValue {
    Int(i64),
    Float(f32),
}

fn read_endian(
    parsed: &ParsedHeader<'_>,
    endian: Endian,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    let mut cursor = Cursor::new(parsed.data, endian);
    let has_face = parsed.elements.iter().any(|e| e.name == "face");
    let builder_init = MeshBuilder::new()
        .with_name("PLY")
        .from_input_of(parsed.data.len());
    let mut builder = if has_face {
        builder_init
    } else {
        builder_init.as_point_cloud()
    };

    // Face `texcoord` lists are gathered in `FaceTexCoords` and applied once every
    // element has been read.
    let mut uvs = FaceTexCoords::new(parsed.keep_corner_uvs, parsed.flip_uv_v);
    for element in &parsed.elements {
        match element.name.as_str() {
            "vertex" => read_vertices(&mut cursor, element, &mut builder, parsed.flip_uv_v)?,
            "face" => read_faces(&mut cursor, element, &mut builder, &mut uvs)?,
            other => {
                return Err(FormatError::Malformed {
                    format: "PLY (binary)",
                    offset: cursor.pos,
                    reason: format!("cannot skip unknown binary element {other:?}"),
                })
            }
        }
    }

    if cursor.pos != parsed.data.len() {
        return Err(FormatError::Malformed {
            format: "PLY (binary)",
            offset: cursor.pos,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    uvs.apply(&mut builder);

    shading.build(builder).map_err(FormatError::Core)
}

fn read_vertices(
    cursor: &mut Cursor<'_>,
    element: &Element,
    builder: &mut MeshBuilder,
    flip_v: bool,
) -> Result<(), FormatError> {
    let plan = FieldPlan::checked_vertex_plan(element, "PLY (binary)")?;
    let has_uvs = plan
        .iter()
        .any(|(field, _)| matches!(field, FieldPlan::Uv(_)));
    for _ in 0..element.count {
        let mut position = [0.0_f32; 3];
        let mut normal = [0.0_f32; 3];
        let mut color = [255u8; 4];
        let mut uv = [0.0_f32; 2];
        for (route, ty) in &plan {
            if let FieldPlan::List(count_ty) = route {
                let count = read_u32_field(cursor, *count_ty)?;
                for _ in 0..count {
                    let _ = cursor.read_scalar(*ty)?;
                }
                continue;
            }
            let v = cursor.read_scalar(*ty)?;
            route_value(v, *route, &mut position, &mut normal, &mut color, &mut uv);
        }
        let mut vert = Vertex::at(Vec3::from_array(position));
        if normal.iter().any(|&n| n != 0.0) {
            vert = vert.with_normal(Vec3::from_array(normal));
        }
        if color != [255, 255, 255, 255] {
            vert = vert.with_color(color);
        }
        if has_uvs {
            builder.mark_texture_coordinates();
            let uv = if flip_v {
                crate::texture_coordinates::flip_vertical(uv)
            } else {
                uv
            };
            vert = vert.with_uv(uv);
        }
        builder.push_vertex(vert);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn route_value(
    v: ScalarValue,
    route: FieldPlan,
    position: &mut [f32; 3],
    normal: &mut [f32; 3],
    color: &mut [u8; 4],
    uv: &mut [f32; 2],
) {
    let numeric = match v {
        ScalarValue::Float(f) => f,
        ScalarValue::Int(n) => n as f32,
    };
    match (v, route) {
        (_, FieldPlan::Position(i)) if i < 3 => position[i] = numeric,
        (_, FieldPlan::Normal(i)) if i < 3 => normal[i] = numeric,
        (_, FieldPlan::Uv(i)) if i < 2 => uv[i] = numeric,
        (ScalarValue::Int(n), FieldPlan::Color(i)) if i < 4 => {
            color[i] = n.clamp(0, 255) as u8;
        }
        _ => {}
    }
}

fn read_faces(
    cursor: &mut Cursor<'_>,
    element: &Element,
    builder: &mut MeshBuilder,
    uvs: &mut FaceTexCoords,
) -> Result<(), FormatError> {
    // Locate the `vertex_indices` list by name. A face may carry further
    // lists (`texcoord`, confidence), and every list must be consumed so the
    // next row's bytes line up.
    // No `vertex_indices` list means nothing to triangulate, but the element's
    // bytes still have to be consumed or a later element reads from the wrong
    // offset. Every list row is consumed by the branches below.
    let indices_prop_idx = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "vertex_indices"))
        .unwrap_or(usize::MAX);

    // A row must consume at least one byte or the loop cannot advance. A face
    // element with no property has no row to read, so a nonzero count is
    // refused rather than walked.
    if element.properties.is_empty() {
        if element.count == 0 {
            return Ok(());
        }
        return Err(FormatError::Malformed {
            format: "PLY (binary)",
            offset: cursor.pos,
            reason: format!(
                "face element declares {} rows and no property to read them from",
                element.count
            ),
        });
    }

    // Scratch space reused per row: the corners of this face and, when the row
    // carries a `texcoord` list, their coordinates.
    let mut corners: Vec<u32> = Vec::with_capacity(4);
    let mut coords: Vec<f32> = Vec::with_capacity(8);
    let texcoord_prop_idx = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "texcoord"));

    for _ in 0..element.count {
        // Consume every declared property in order. Only vertex_indices and
        // texcoord are kept.
        corners.clear();
        coords.clear();
        for (i, prop) in element.properties.iter().enumerate() {
            let Property::List {
                count_ty, elem_ty, ..
            } = prop
            else {
                let Property::Scalar { ty, .. } = prop else {
                    continue;
                };
                let _ = cursor.read_scalar(*ty)?;
                continue;
            };
            let poly_n = read_u32_field(cursor, *count_ty)?;
            if i == indices_prop_idx {
                // The geometry list. Read every corner before fan-triangulating:
                // `FaceTexCoords` needs them whatever the polygon size.
                for _ in 0..poly_n {
                    corners.push(read_u32_field(cursor, *elem_ty)?);
                }
                if poly_n >= 3 {
                    let first = corners[0];
                    for pair in corners[1..].windows(2) {
                        builder.push_triangle(first, pair[0], pair[1]);
                    }
                }
            } else if Some(i) == texcoord_prop_idx {
                for _ in 0..poly_n {
                    coords.push(match cursor.read_scalar(*elem_ty)? {
                        ScalarValue::Float(f) => f,
                        ScalarValue::Int(n) => n as f32,
                    });
                }
            } else {
                // Non-geometry list (confidence, ...): discard n values.
                for _ in 0..poly_n {
                    let _ = cursor.read_scalar(*elem_ty)?;
                }
            }
        }
        // The coordinate list is `u v` per corner, in the same order as the
        // corner indices, and may have been declared before or after them.
        if texcoord_prop_idx.is_some() && indices_prop_idx != usize::MAX {
            uvs.face(&corners, &coords)?;
        }
    }
    Ok(())
}

fn read_u32_field(cursor: &mut Cursor<'_>, ty: ScalarType) -> Result<u32, FormatError> {
    let value = cursor.read_scalar(ty)?;
    match value {
        ScalarValue::Int(n) => u32::try_from(n).ok(),
        ScalarValue::Float(f)
            if f >= 0.0 && f64::from(f) <= f64::from(u32::MAX) && f.fract() == 0.0 =>
        {
            Some(f as u32)
        }
        ScalarValue::Float(_) => None,
    }
    .ok_or_else(|| FormatError::Malformed {
        format: "PLY (binary)",
        offset: cursor.pos,
        reason: format!("list count or index must be a non-negative u32 integer, got {value:?}"),
    })
}

#[cfg(test)]
mod tests;
