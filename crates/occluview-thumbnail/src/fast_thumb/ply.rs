//! Fast ASCII and binary point-cloud PLY thumbnail reader.

use occluview_core::{Mesh, MeshBuilder, Vertex};
use occluview_formats::FormatError;
use occluview_formats::ply::header::{self, Format as PlyFormat, Property, ScalarType};

use super::cluster::{FAST_POINT_CLOUD_TARGET, sample_stride};
use super::push_finite_point;

/// Read a single-element vertex PLY point cloud; surface PLYs, extra elements,
/// and unsupported vertex layouts return `Err(Deferred)`.
pub(super) fn fast_ply_thumbnail_mesh(bytes: &[u8]) -> Result<Mesh, FormatError> {
    let parsed = header::parse(bytes)?;
    let Some(vertex_element) = parsed.elements.first() else {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "header declares no elements".to_string(),
        });
    };
    if vertex_element.name != "vertex" {
        return Err(FormatError::Deferred {
            format: "PLY",
            reason: "fast thumbnail path requires vertex element first".to_string(),
        });
    }
    if parsed.elements.len() > 1 {
        return Err(FormatError::Deferred {
            format: "PLY",
            reason: "PLY declares elements beyond vertex; defer to the full reader".to_string(),
        });
    }
    let layout = PlyVertexLayout::from_properties(&vertex_element.properties)?;
    let stride = sample_stride(vertex_element.count, FAST_POINT_CLOUD_TARGET);
    let mut builder = MeshBuilder::new()
        .with_name("PLY")
        .as_point_cloud()
        .reserve(vertex_element.count.div_ceil(stride), 0);
    match parsed.format {
        PlyFormat::Ascii => fast_ply_ascii_vertices(&parsed, &layout, stride, &mut builder)?,
        PlyFormat::BinaryLittleEndian => {
            fast_ply_binary_vertices(&parsed, &layout, stride, &mut builder, Endian::Little)?;
        }
        PlyFormat::BinaryBigEndian => {
            fast_ply_binary_vertices(&parsed, &layout, stride, &mut builder, Endian::Big)?;
        }
    }
    builder.build_for_preview().map_err(FormatError::Core)
}

#[derive(Clone, Copy)]
struct PlyVertexLayout {
    row_size: usize,
    x: PlyScalarField,
    y: PlyScalarField,
    z: PlyScalarField,
    red: Option<PlyScalarField>,
    green: Option<PlyScalarField>,
    blue: Option<PlyScalarField>,
    alpha: Option<PlyScalarField>,
    normal: [Option<PlyScalarField>; 3],
}

#[derive(Clone, Copy)]
struct PlyScalarField {
    offset: usize,
    property_index: usize,
    ty: ScalarType,
}

impl PlyVertexLayout {
    fn from_properties(properties: &[Property]) -> Result<Self, FormatError> {
        let mut row_size = 0usize;
        let mut x = None;
        let mut y = None;
        let mut z = None;
        let mut red = None;
        let mut green = None;
        let mut blue = None;
        let mut alpha = None;
        let mut normal = [None; 3];
        for (property_index, property) in properties.iter().enumerate() {
            let Property::Scalar { name, ty } = property else {
                return Err(FormatError::Deferred {
                    format: "PLY",
                    reason: "fast thumbnail path requires scalar vertex properties".to_string(),
                });
            };
            let field = PlyScalarField {
                offset: row_size,
                property_index,
                ty: *ty,
            };
            match name.as_str() {
                "x" => x = Some(field),
                "y" => y = Some(field),
                "z" => z = Some(field),
                "red" | "r" => red = Some(field),
                "green" | "g" => green = Some(field),
                "blue" | "b" => blue = Some(field),
                "alpha" | "a" => alpha = Some(field),
                "nx" => normal[0] = Some(field),
                "ny" => normal[1] = Some(field),
                "nz" => normal[2] = Some(field),
                _ => {}
            }
            row_size = row_size
                .checked_add(ty.byte_size())
                .ok_or(FormatError::Malformed {
                    format: "PLY",
                    offset: 0,
                    reason: "vertex row size overflowed".to_string(),
                })?;
        }
        Ok(Self {
            row_size,
            x: x.ok_or(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: "vertex properties missing x".to_string(),
            })?,
            y: y.ok_or(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: "vertex properties missing y".to_string(),
            })?,
            z: z.ok_or(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: "vertex properties missing z".to_string(),
            })?,
            red,
            green,
            blue,
            alpha,
            normal,
        })
    }

    fn has_color(&self) -> bool {
        self.red.is_some() || self.green.is_some() || self.blue.is_some() || self.alpha.is_some()
    }
}

fn fast_ply_ascii_vertices(
    parsed: &header::ParsedHeader<'_>,
    layout: &PlyVertexLayout,
    stride: usize,
    builder: &mut MeshBuilder,
) -> Result<(), FormatError> {
    let text = std::str::from_utf8(parsed.data).map_err(|_| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "ASCII body is not valid UTF-8".to_string(),
    })?;
    let vertex_count = parsed.elements[0].count;
    let declared_fields = parsed.elements[0].properties.len();
    let mut lines = text.lines();
    for index in 0..vertex_count {
        let line = lines.next().ok_or(FormatError::Malformed {
            format: "PLY",
            offset: parsed.data.len(),
            reason: "vertex body ended before the declared count".to_string(),
        })?;
        if index % stride != 0 {
            continue;
        }
        let tokens: Vec<&str> = line.split_ascii_whitespace().collect();
        if tokens.len() != declared_fields {
            return Err(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: format!(
                    "vertex row has {} fields, expected {declared_fields}",
                    tokens.len()
                ),
            });
        }
        let mut vertex = Vertex::at(glam::Vec3::new(
            parse_ascii_scalar(tokens.get(layout.x.property_index).copied())?,
            parse_ascii_scalar(tokens.get(layout.y.property_index).copied())?,
            parse_ascii_scalar(tokens.get(layout.z.property_index).copied())?,
        ));
        if layout.has_color() {
            let color = parse_ply_ascii_color(tokens.as_slice(), layout)?;
            vertex = vertex.with_color(color);
        }
        for (axis, field) in layout.normal.into_iter().enumerate() {
            if let Some(field) = field {
                vertex.normal[axis] =
                    parse_ascii_scalar(tokens.get(field.property_index).copied())?;
            }
        }
        push_finite_point(builder, vertex);
    }
    if lines.any(|line| line.split_ascii_whitespace().next().is_some()) {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    Ok(())
}

fn parse_ascii_scalar(token: Option<&str>) -> Result<f32, FormatError> {
    let Some(token) = token else {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "vertex line ended before required position fields".to_string(),
        });
    };
    token.parse::<f32>().map_err(|_| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "bad numeric field".to_string(),
    })
}

fn parse_ply_ascii_color(
    tokens: &[&str],
    layout: &PlyVertexLayout,
) -> Result<[u8; 4], FormatError> {
    let mut color = [255, 255, 255, 255];
    for (channel, field) in [layout.red, layout.green, layout.blue, layout.alpha]
        .into_iter()
        .enumerate()
    {
        if let Some(field) = field {
            color[channel] =
                parse_color_field(tokens.get(field.property_index).copied(), field.ty)?;
        }
    }
    Ok(color)
}

fn parse_color_field(token: Option<&str>, ty: ScalarType) -> Result<u8, FormatError> {
    let Some(token) = token else {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "vertex line ended before color field".to_string(),
        });
    };
    let channel = if matches!(ty, ScalarType::Float | ScalarType::Double) {
        token
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8)
    } else {
        token
            .parse::<i64>()
            .ok()
            .map(|value| value.clamp(0, 255) as u8)
    };
    channel.ok_or_else(|| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "bad color field".to_string(),
    })
}

fn fast_ply_binary_vertices(
    parsed: &header::ParsedHeader<'_>,
    layout: &PlyVertexLayout,
    stride: usize,
    builder: &mut MeshBuilder,
    endian: Endian,
) -> Result<(), FormatError> {
    let vertex_count = parsed.elements[0].count;
    let expected_len = layout
        .row_size
        .checked_mul(vertex_count)
        .ok_or(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "vertex data length overflowed".to_string(),
        })?;
    if parsed.data.len() > expected_len {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: expected_len,
            reason: "data remains after the declared elements".to_string(),
        });
    }
    if parsed.data.len() < expected_len {
        return Err(FormatError::Truncated {
            format: "PLY",
            expected: expected_len,
            got: parsed.data.len(),
        });
    }

    for index in (0..vertex_count).step_by(stride) {
        let start = index * layout.row_size;
        let row = &parsed.data[start..start + layout.row_size];
        let mut vertex = Vertex::at(glam::Vec3::new(
            read_scalar_f32(row, layout.x, endian)?,
            read_scalar_f32(row, layout.y, endian)?,
            read_scalar_f32(row, layout.z, endian)?,
        ));
        if layout.has_color() {
            let mut color = [255, 255, 255, 255];
            for (channel, field) in [layout.red, layout.green, layout.blue, layout.alpha]
                .into_iter()
                .enumerate()
            {
                if let Some(field) = field {
                    color[channel] = read_scalar_u8(row, field, endian)?;
                }
            }
            vertex = vertex.with_color(color);
        }
        for (axis, field) in layout.normal.into_iter().enumerate() {
            if let Some(field) = field {
                vertex.normal[axis] = read_scalar_f32(row, field, endian)?;
            }
        }
        push_finite_point(builder, vertex);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

fn read_scalar_f32(row: &[u8], field: PlyScalarField, endian: Endian) -> Result<f32, FormatError> {
    let bytes = scalar_bytes(row, field)?;
    Ok(match field.ty {
        ScalarType::Char => i8::from_ne_bytes([bytes[0]]) as f32,
        ScalarType::Uchar => bytes[0] as f32,
        ScalarType::Short => match endian {
            Endian::Little => i16::from_le_bytes([bytes[0], bytes[1]]) as f32,
            Endian::Big => i16::from_be_bytes([bytes[0], bytes[1]]) as f32,
        },
        ScalarType::Ushort => match endian {
            Endian::Little => u16::from_le_bytes([bytes[0], bytes[1]]) as f32,
            Endian::Big => u16::from_be_bytes([bytes[0], bytes[1]]) as f32,
        },
        ScalarType::Int => match endian {
            Endian::Little => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
            Endian::Big => i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
        },
        ScalarType::Uint => match endian {
            Endian::Little => u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
            Endian::Big => u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32,
        },
        ScalarType::Float => match endian {
            Endian::Little => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            Endian::Big => f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        },
        ScalarType::Double => match endian {
            Endian::Little => f64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]) as f32,
            Endian::Big => f64::from_be_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]) as f32,
        },
    })
}

fn read_scalar_u8(row: &[u8], field: PlyScalarField, endian: Endian) -> Result<u8, FormatError> {
    let value = read_scalar_f32(row, field, endian)?;
    if !value.is_finite() {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: format!("bad color field {value:?}"),
        });
    }
    Ok(
        if matches!(field.ty, ScalarType::Float | ScalarType::Double) {
            (value.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            value.round().clamp(0.0, 255.0) as u8
        },
    )
}

fn scalar_bytes(row: &[u8], field: PlyScalarField) -> Result<&[u8], FormatError> {
    row.get(field.offset..field.offset + field.ty.byte_size())
        .ok_or(FormatError::Truncated {
            format: "PLY",
            expected: field.offset + field.ty.byte_size(),
            got: row.len(),
        })
}
