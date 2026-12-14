//! PLY header parser.
//!
//! The header must begin with the bytes `ply` and declare a `format`; it ends at
//! the first `end_header` line. Element and property lines are kept in
//! declaration order, `comment` and `obj_info` lines fill [`TextureComments`],
//! and a line with any other keyword is ignored. A leading UTF-8 BOM is accepted.

use std::str::FromStr;

use crate::error::FormatError;

/// Byte layout of the element data that follows the header.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// Whitespace-separated text rows.
    Ascii,
    /// Fixed-width binary fields in little-endian order.
    BinaryLittleEndian,
    /// Fixed-width binary fields in big-endian order.
    BinaryBigEndian,
}

/// Type of a single property value, as declared in the header.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScalarType {
    /// Signed 8-bit integer.
    Char,
    /// Unsigned 8-bit integer.
    Uchar,
    /// Signed 16-bit integer.
    Short,
    /// Unsigned 16-bit integer.
    Ushort,
    /// Signed 32-bit integer.
    Int,
    /// Unsigned 32-bit integer.
    Uint,
    /// 32-bit IEEE 754 value.
    Float,
    /// 64-bit IEEE 754 value, narrowed to `f32` on read.
    Double,
}

impl ScalarType {
    /// Returns the encoded width in bytes.
    #[must_use]
    pub const fn byte_size(self) -> usize {
        match self {
            ScalarType::Char | ScalarType::Uchar => 1,
            ScalarType::Short | ScalarType::Ushort => 2,
            ScalarType::Int | ScalarType::Uint | ScalarType::Float => 4,
            ScalarType::Double => 8,
        }
    }
}

impl FromStr for ScalarType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "char" | "int8" => Ok(Self::Char),
            "uchar" | "uint8" => Ok(Self::Uchar),
            "short" | "int16" => Ok(Self::Short),
            "ushort" | "uint16" => Ok(Self::Ushort),
            "int" | "int32" => Ok(Self::Int),
            "uint" | "uint32" => Ok(Self::Uint),
            "float" | "float32" => Ok(Self::Float),
            "double" | "float64" => Ok(Self::Double),
            _ => Err(()),
        }
    }
}

/// One declared property of an element, either a scalar or a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Property {
    /// A single value.
    Scalar {
        /// Name used to route the value, such as `x` or `red`.
        name: String,
        /// Declared type of the value.
        ty: ScalarType,
    },
    /// A length-prefixed sequence of values.
    List {
        /// Name used to route the values.
        name: String,
        /// Type of the leading element count.
        count_ty: ScalarType,
        /// Type of each list element.
        elem_ty: ScalarType,
    },
}

impl Property {
    /// Returns the property name as declared in the header.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Property::Scalar { name, .. } | Property::List { name, .. } => name,
        }
    }
}

/// One `element` declaration and the properties that follow it.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Element name, such as `vertex` or `face`.
    pub name: String,
    /// Number of rows declared for this element.
    pub count: usize,
    /// Properties in declaration order, one per column.
    pub properties: Vec<Property>,
}

/// Texture metadata gathered from header comments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureComments {
    /// `Some(true)` for top-left, `Some(false)` for bottom-left, `None` if undeclared.
    pub uv_top_left: Option<bool>,
    /// File name from a `TextureFile` comment.
    pub file: Option<String>,
    /// Lowercased format from an `OccluViewTextureFormat` comment.
    pub format: Option<String>,
    /// Concatenated payload from `OccluViewTextureBase64` comments.
    pub encoded: Option<String>,
    /// `true` when the payload exceeded the decode cap and `encoded` was dropped.
    pub encoded_too_long: bool,
}

/// Parsed header fields and the payload that follows `end_header`.
#[derive(Clone, Debug)]
pub struct ParsedHeader<'a> {
    /// `true` when V is flipped to the renderer's top-left convention. An origin comment
    /// wins; otherwise an embedded payload implies top-left and a plain file bottom-left.
    pub flip_uv_v: bool,
    /// Byte layout used for the payload.
    pub format: Format,
    /// Element declarations in header order.
    pub elements: Vec<Element>,
    /// Texture metadata found in header comments.
    pub texture: TextureComments,
    /// Bytes after `end_header`.
    pub data: &'a [u8],
    /// Whether face `texcoord` lists are kept. `parse` sets `true`; the loader
    /// clears it when no image can be sampled.
    pub keep_corner_uvs: bool,
}

/// Parse the PLY header from `bytes`. A leading UTF-8 BOM is accepted and
/// stripped; the returned `data` slice starts after the `end_header` line.
///
/// # Errors
/// [`FormatError::BadSignature`], [`FormatError::Malformed`] or [`FormatError::Truncated`].
pub fn parse(bytes: &[u8]) -> Result<ParsedHeader<'_>, FormatError> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);

    // Split at `end_header` first: the data section may contain arbitrary bytes.

    if !bytes.starts_with(b"ply") {
        return Err(FormatError::BadSignature {
            format: "PLY",
            offset: 0,
        });
    }

    let header_end_line = match end_header_offset(bytes) {
        Some(at) => at,
        None => {
            if bytes.starts_with(b"ply\nend_header") {
                "ply\n".len()
            } else {
                return Err(FormatError::Truncated {
                    format: "PLY",
                    expected: bytes.len() + 1,
                    got: bytes.len(),
                });
            }
        }
    };

    let after = header_end_line + "end_header".len();
    let mut data_start = after;
    if bytes.get(data_start) == Some(&b'\r') {
        data_start += 1;
    }
    if bytes.get(data_start) == Some(&b'\n') {
        data_start += 1;
    }
    let data = &bytes[data_start..];

    let header_bytes = &bytes[..header_end_line];
    let header_text = std::str::from_utf8(header_bytes).map_err(|_| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "header is not valid UTF-8".to_string(),
    })?;

    let mut format: Option<Format> = None;
    let mut elements: Vec<Element> = Vec::new();
    let mut texture = TextureComments::default();
    let encoded_ceiling = super::max_encoded_bytes();

    for line in header_text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("ply") {
            continue;
        }
        let keyword = line.split_whitespace().next().unwrap_or_default();
        if keyword.eq_ignore_ascii_case("comment") || keyword.eq_ignore_ascii_case("obj_info") {
            read_comment(line, &mut texture, encoded_ceiling);
            continue;
        }
        if let Some(rest) = line.strip_prefix("format ") {
            format = Some(parse_format_kind(rest)?);
            continue;
        }
        if let Some(rest) = line.strip_prefix("element ") {
            elements.push(parse_element_line(rest)?);
            continue;
        }
        if let Some(rest) = line.strip_prefix("property ") {
            push_property(&mut elements, rest)?;
        }
    }

    let format = format.ok_or(FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "header has no 'format' line".to_string(),
    })?;

    if elements.is_empty() {
        return Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "header declares no elements".to_string(),
        });
    }

    let flip_uv_v = !texture.uv_top_left.unwrap_or(texture.encoded.is_some());
    Ok(ParsedHeader {
        flip_uv_v,
        format,
        elements,
        texture,
        data,
        keep_corner_uvs: true,
    })
}

/// Offset of the `e` in the first `end_header` line, or `None` when no line ends the header.
fn end_header_offset(bytes: &[u8]) -> Option<usize> {
    let needle = b"\nend_header";
    let mut search_from = 0usize;
    while let Some(idx) = first_subslice(&bytes[search_from..], needle) {
        let abs = search_from + idx;
        let line_start = abs + 1;
        let after_kw = line_start + "end_header".len();
        let terminator_ok = matches!(bytes.get(after_kw).copied(), None | Some(b'\n' | b'\r'));
        if terminator_ok {
            return Some(line_start);
        }
        search_from = abs + 1;
    }
    None
}

fn read_comment(line: &str, texture: &mut TextureComments, encoded_ceiling: usize) {
    let mut tokens = line.split_whitespace();
    let _ = tokens.next();
    let Some(keyword) = tokens.next() else {
        return;
    };
    let rest = line
        .split_once(char::is_whitespace)
        .map(|(_, rest)| rest.trim_start())
        .and_then(|rest| rest.split_once(char::is_whitespace).map(|(_, tail)| tail))
        .unwrap_or_default();
    if keyword.eq_ignore_ascii_case("texturecoordinateorigin") {
        match rest.trim().to_ascii_lowercase().as_str() {
            "top-left" => texture.uv_top_left = Some(true),
            "bottom-left" => texture.uv_top_left = Some(false),
            _ => {}
        }
    } else if keyword.eq_ignore_ascii_case("generated")
        && rest.trim().eq_ignore_ascii_case("by OccluView")
        && texture.uv_top_left.is_none()
    {
        texture.uv_top_left = Some(true);
    } else if keyword.eq_ignore_ascii_case("texturefile") {
        let name = rest.trim().trim_matches('"').trim();
        if !name.is_empty() {
            texture.file = Some(name.to_owned());
        }
    } else if keyword.eq_ignore_ascii_case("occluviewtextureformat") {
        let name = rest.trim();
        if !name.is_empty() {
            texture.format = Some(name.to_ascii_lowercase());
        }
    } else if keyword.eq_ignore_ascii_case("occluviewtexturebase64") {
        if texture.encoded_too_long {
            return;
        }
        let chunk = rest.trim();
        let accumulated = texture.encoded.as_ref().map_or(0, String::len);
        if accumulated.saturating_add(chunk.len()) > encoded_ceiling {
            texture.encoded_too_long = true;
            texture.encoded = None;
            return;
        }
        texture
            .encoded
            .get_or_insert_with(String::new)
            .push_str(chunk);
    }
}

fn parse_format_kind(rest: &str) -> Result<Format, FormatError> {
    let kind = rest
        .split_whitespace()
        .next()
        .ok_or(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "empty format line".to_string(),
        })?;
    match kind {
        "ascii" => Ok(Format::Ascii),
        "binary_little_endian" => Ok(Format::BinaryLittleEndian),
        "binary_big_endian" => Ok(Format::BinaryBigEndian),
        other => Err(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: format!("unknown format variant: {other}"),
        }),
    }
}

fn parse_element_line(rest: &str) -> Result<Element, FormatError> {
    let mut parts = rest.split_whitespace();
    let name = parts
        .next()
        .ok_or(malformed("element without name", rest))?;
    let count_str = parts
        .next()
        .ok_or(malformed("element without count", rest))?;
    let count = count_str
        .parse::<usize>()
        .map_err(|_| malformed("bad element count", count_str))?;
    Ok(Element {
        name: name.to_string(),
        count,
        properties: Vec::new(),
    })
}

fn push_property(elements: &mut [Element], rest: &str) -> Result<(), FormatError> {
    let elem = elements.last_mut().ok_or(FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "property before any element".to_string(),
    })?;
    elem.properties.push(parse_property(rest)?);
    Ok(())
}

fn malformed(reason: &str, ctx: &str) -> FormatError {
    FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: format!("{reason}: {ctx:?}"),
    }
}

fn first_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn parse_property(rest: &str) -> Result<Property, FormatError> {
    let mut tokens = rest.split_whitespace();
    let first = tokens.next().ok_or(FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: format!("empty property: {rest:?}"),
    })?;

    if first == "list" {
        let count_ty = ScalarType::from_str(tokens.next().ok_or(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "list property missing count type".to_string(),
        })?)
        .map_err(|()| FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "list property has bad count type".to_string(),
        })?;
        let elem_ty = ScalarType::from_str(tokens.next().ok_or(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "list property missing element type".to_string(),
        })?)
        .map_err(|()| FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "list property has bad element type".to_string(),
        })?;
        let name = tokens.next().ok_or(FormatError::Malformed {
            format: "PLY",
            offset: 0,
            reason: "list property missing name".to_string(),
        })?;
        return Ok(Property::List {
            name: name.to_string(),
            count_ty,
            elem_ty,
        });
    }

    let ty = ScalarType::from_str(first).map_err(|()| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: format!("unknown property type: {first:?}"),
    })?;
    let name = tokens.next().ok_or(FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: format!("property without name: {rest:?}"),
    })?;
    Ok(Property::Scalar {
        name: name.to_string(),
        ty,
    })
}

#[cfg(test)]
mod tests;
