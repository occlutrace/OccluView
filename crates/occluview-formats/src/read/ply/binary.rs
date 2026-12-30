//! PLY binary reader for little- and big-endian files; unknown scalar elements are skipped.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "scalars narrow to f32, and list counts and indices are range-checked"
)]

use glam::Vec3;
use occluview_core::{Mesh, MeshBuilder, Vertex};

use super::Faces;
use super::header::{Element, ParsedHeader, Property, ScalarType};
use super::plan::{FieldPlan, WideColors};
use crate::error::FormatError;

pub(super) fn read_le_shaded(
    parsed: &ParsedHeader<'_>,
    shading: crate::MeshShading,
) -> Result<Mesh, FormatError> {
    read_endian(parsed, Endian::Little, shading)
}

pub(super) fn read_be_shaded(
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

#[derive(Clone)]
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

    fn take(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        let Some(end) = self.pos.checked_add(n) else {
            return Err(FormatError::Truncated {
                format: "PLY (binary)",
                expected: self.pos.saturating_add(n),
                got: self.bytes.len(),
            });
        };
        if end > self.bytes.len() {
            return Err(FormatError::Truncated {
                format: "PLY (binary)",
                expected: end,
                got: self.bytes.len(),
            });
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_scalar(&mut self, ty: ScalarType) -> Result<ScalarValue, FormatError> {
        Ok(match ty {
            ScalarType::Char => ScalarValue::Int(i64::from(i8::from_ne_bytes([self.take_byte()?]))),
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
            // PLY `double` narrows to f32; a non-finite or overflowing value is refused.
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

    fn take_byte(&mut self) -> Result<u8, FormatError> {
        Ok(*self.take(1)?.first().ok_or(FormatError::Malformed {
            format: "PLY (binary)",
            offset: self.pos,
            reason: "expected 1 byte, got 0".to_string(),
        })?)
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], FormatError> {
        self.take(N)?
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
    let has_face = parsed
        .elements
        .iter()
        .any(|e| e.name == "face" && e.count > 0);
    let builder_init = MeshBuilder::new()
        .with_name("PLY")
        .from_input_of(parsed.data.len());
    let mut builder = if has_face {
        builder_init
    } else {
        builder_init.as_point_cloud()
    };

    let mut faces = Faces::new(
        &parsed.elements,
        "PLY (binary)",
        parsed.keep_corner_uvs,
        parsed.flip_uv_v,
    );
    for element in &parsed.elements {
        match element.name.as_str() {
            "vertex" => read_vertices(&mut cursor, element, &mut builder, parsed.flip_uv_v)?,
            "face" => read_faces(&mut cursor, element, &mut builder, &mut faces)?,
            _ => skip_element(&mut cursor, element)?,
        }
    }
    faces.finish(&mut builder)?;

    if cursor.pos != parsed.data.len() {
        return Err(FormatError::Malformed {
            format: "PLY (binary)",
            offset: cursor.pos,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    faces.apply(&mut builder);

    shading.build(builder).map_err(FormatError::Core)
}

/// Step over the rows of an element this reader does not know. An element with a list is
/// refused, as in ASCII: it can hold the surface itself, like triangle strips.
fn skip_element(cursor: &mut Cursor<'_>, element: &Element) -> Result<(), FormatError> {
    let mut row_bytes = 0;
    for property in &element.properties {
        match property {
            Property::Scalar { ty, .. } => row_bytes += ty.byte_size(),
            Property::List { .. } => {
                return Err(FormatError::Malformed {
                    format: "PLY (binary)",
                    offset: cursor.pos,
                    reason: "cannot skip unknown list element".to_string(),
                });
            }
        }
    }
    cursor.take(element.count.saturating_mul(row_bytes))?;
    Ok(())
}

fn read_vertices(
    cursor: &mut Cursor<'_>,
    element: &Element,
    builder: &mut MeshBuilder,
    flip_v: bool,
) -> Result<(), FormatError> {
    let mut plan = FieldPlan::checked_vertex_plan(element, "PLY (binary)")?;
    if let Some(open) = WideColors::open_in(&plan) {
        wide_colors(cursor.clone(), &plan, element.count, open)?.apply(&mut plan);
    }
    let has_uvs = super::plan::has_texture_coordinates(&plan);
    if has_uvs {
        builder.mark_texture_coordinates();
    }
    for _ in 0..element.count {
        let mut fields = VertexFields::new();
        for (route, ty) in &plan {
            if let FieldPlan::List(count_ty) = route {
                let count = read_u32_field(cursor, *count_ty)?;
                for _ in 0..count {
                    // Unused list element value, read errors still propagate.
                    let _ = cursor.read_scalar(*ty)?;
                }
                continue;
            }
            let v = cursor.read_scalar(*ty)?;
            route_value(v, *route, &mut fields);
        }
        let mut vert = Vertex::at(Vec3::from_array(fields.position));
        if fields.normal.iter().any(|&n| n != 0.0) {
            vert = vert.with_normal(Vec3::from_array(fields.normal));
        }
        if fields.color != [255, 255, 255, 255] {
            vert = vert.with_color(fields.color);
        }
        if has_uvs {
            let uv = if flip_v {
                crate::support::texture_coordinates::flip_vertical(fields.uv)
            } else {
                fields.uv
            };
            vert = vert.with_uv(uv);
        }
        builder.push_vertex(vert);
    }
    Ok(())
}

/// Which color ranges the values of the vertex rows show to be wide, stopping once all `open` are.
fn wide_colors(
    mut cursor: Cursor<'_>,
    plan: &[(FieldPlan, ScalarType)],
    rows: usize,
    open: WideColors,
) -> Result<WideColors, FormatError> {
    let mut seen = WideColors::default();
    for _ in 0..rows {
        for (route, ty) in plan {
            if let FieldPlan::List(count_ty) = route {
                for _ in 0..read_u32_field(&mut cursor, *count_ty)? {
                    let _ = cursor.read_scalar(*ty)?;
                }
                continue;
            }
            match cursor.read_scalar(*ty)? {
                ScalarValue::Int(value) => seen.see_integer(*route, *ty, value),
                ScalarValue::Float(value) => seen.see_float(*route, value),
            }
        }
        if seen == open {
            break;
        }
    }
    Ok(seen)
}

struct VertexFields {
    position: [f32; 3],
    normal: [f32; 3],
    color: [u8; 4],
    uv: [f32; 2],
}

impl VertexFields {
    fn new() -> Self {
        Self {
            position: [0.0; 3],
            normal: [0.0; 3],
            color: [255; 4],
            uv: [0.0; 2],
        }
    }
}

fn route_value(v: ScalarValue, route: FieldPlan, fields: &mut VertexFields) {
    let numeric = match v {
        ScalarValue::Float(f) => f,
        ScalarValue::Int(n) => n as f32,
    };
    match (v, route) {
        (_, FieldPlan::Position(i)) if i < 3 => fields.position[i] = numeric,
        (_, FieldPlan::Normal(i)) if i < 3 => fields.normal[i] = numeric,
        (_, FieldPlan::Uv(i)) if i < 2 => fields.uv[i] = numeric,
        (ScalarValue::Int(n), FieldPlan::Color { channel, white }) => {
            fields.color[channel] = super::color::from_integer(n, white);
        }
        (ScalarValue::Float(f), FieldPlan::Color { channel, white }) => {
            fields.color[channel] = super::color::from_float(f, white);
        }
        _ => {}
    }
}

fn read_faces(
    cursor: &mut Cursor<'_>,
    element: &Element,
    builder: &mut MeshBuilder,
    faces: &mut Faces,
) -> Result<(), FormatError> {
    let indices_prop_idx = super::plan::face_corner_list(element).unwrap_or(usize::MAX);

    if indices_prop_idx == usize::MAX
        && element
            .properties
            .iter()
            .any(|p| matches!(p, Property::List { .. }))
    {
        return Err(FormatError::Malformed {
            format: "PLY (binary)",
            offset: cursor.pos,
            reason: "face element has no vertex_indices list".to_string(),
        });
    }

    // A nonzero row count with no property would consume nothing.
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

    let mut corners: Vec<u32> = Vec::with_capacity(4);
    let mut coords: Vec<f32> = Vec::with_capacity(8);
    let texcoord_prop_idx = element
        .properties
        .iter()
        .position(|p| matches!(p, Property::List { name, .. } if name == "texcoord"));

    for _ in 0..element.count {
        corners.clear();
        coords.clear();
        let face_offset = cursor.pos;
        for (i, prop) in element.properties.iter().enumerate() {
            match prop {
                Property::Scalar { ty, .. } => {
                    // Unused scalar property value, read errors still propagate.
                    let _ = cursor.read_scalar(*ty)?;
                }
                Property::List {
                    count_ty, elem_ty, ..
                } => {
                    let poly_n = read_u32_field(cursor, *count_ty)?;
                    if i == indices_prop_idx {
                        for _ in 0..poly_n {
                            corners.push(read_u32_field(cursor, *elem_ty)?);
                        }
                    } else if Some(i) == texcoord_prop_idx {
                        for _ in 0..poly_n {
                            coords.push(match cursor.read_scalar(*elem_ty)? {
                                ScalarValue::Float(f) => f,
                                ScalarValue::Int(n) => n as f32,
                            });
                        }
                    } else {
                        for _ in 0..poly_n {
                            // Unused list element value, read errors still propagate.
                            let _ = cursor.read_scalar(*elem_ty)?;
                        }
                    }
                }
            }
        }
        let face_coords = texcoord_prop_idx.map(|_| coords.as_slice());
        faces.push_face(builder, &corners, face_coords, face_offset)?;
    }
    Ok(())
}

fn read_u32_field(cursor: &mut Cursor<'_>, ty: ScalarType) -> Result<u32, FormatError> {
    let whole = |value: f64| {
        (value >= 0.0 && value <= f64::from(u32::MAX) && value.fract() == 0.0)
            .then_some(value as u32)
    };
    // A double is not narrowed to f32 here: that would round an index past 2^24.
    let value = if matches!(ty, ScalarType::Double) {
        let bytes = cursor.take_array::<8>()?;
        whole(cursor.endian.read_f64(bytes))
    } else {
        match cursor.read_scalar(ty)? {
            ScalarValue::Int(n) => u32::try_from(n).ok(),
            ScalarValue::Float(f) => whole(f64::from(f)),
        }
    };
    value.ok_or_else(|| FormatError::Malformed {
        format: "PLY (binary)",
        offset: cursor.pos,
        reason: "list count or index must be a non-negative u32 integer".to_string(),
    })
}

#[cfg(test)]
mod tests;
