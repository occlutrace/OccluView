//! PLY header parser.
//!
//! Produces a [`ParsedHeader`] for the ASCII and binary data readers. The header
//! is UTF-8 text; a non-UTF-8 header is malformed.

use crate::error::FormatError;
use std::str::FromStr;

/// The data encoding declared by the `format` line.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Format {
    /// `format ascii 1.0`
    Ascii,
    /// `format binary_little_endian 1.0`
    BinaryLittleEndian,
    /// `format binary_big_endian 1.0`
    BinaryBigEndian,
}

/// A scalar data type a property can have.
///
/// The PLY names are accepted, plus the intN/uintN/floatN aliases.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScalarType {
    /// `char`: 1-byte signed.
    Char,
    /// `uchar`: 1-byte unsigned. (Vertex colors use this.)
    Uchar,
    /// `short`: 2-byte signed.
    Short,
    /// `ushort`: 2-byte unsigned.
    Ushort,
    /// `int`: 4-byte signed.
    Int,
    /// `uint`: 4-byte unsigned.
    Uint,
    /// `float`: 4-byte IEEE.
    Float,
    /// `double`: 8-byte IEEE.
    Double,
}

impl ScalarType {
    /// Size in bytes when encoded in binary.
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

/// A single property declaration inside an element.
#[derive(Clone, Debug, PartialEq)]
pub enum Property {
    /// `property <type> <name>`, a single scalar.
    Scalar {
        /// The property's name (`x`, `red`, `nx`, …).
        name: String,
        /// Declared scalar type.
        ty: ScalarType,
    },
    /// `property list <count_ty> <elem_ty> <name>`, a variable-length list.
    /// Faces use this for vertex indices.
    List {
        /// The list's name (e.g. `vertex_indices`).
        name: String,
        /// Scalar type encoding the per-row element count.
        count_ty: ScalarType,
        /// Scalar type of each list element.
        elem_ty: ScalarType,
    },
}

impl Property {
    /// The property's name (`x`, `red`, `vertex_indices`, …).
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Property::Scalar { name, .. } | Property::List { name, .. } => name,
        }
    }
}

/// One element block of the header (`element vertex N { properties }`).
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Element name (`vertex`, `face`, `edge`, …).
    pub name: String,
    /// How many instances of this element are in the data section.
    pub count: usize,
    /// Declared properties, in order.
    pub properties: Vec<Property>,
}

/// Texture information carried by `comment` and `obj_info` lines.
///
/// `TextureFile` names an image beside the file; `OccluViewTexture*` carries one
/// inline. Current exports write neither, and both are still read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextureComments {
    /// `Some(true)` for top-left origin, `Some(false)` for bottom-left, `None`
    /// when the header declares nothing.
    pub uv_top_left: Option<bool>,
    /// The image file the header names, if it names one.
    pub file: Option<String>,
    /// Declared payload format, lowercased (`png`, `jpeg`), when the header names one.
    /// A value this build does not know is left undecoded rather than guessed:
    /// an image the decoder mistakes for another format is worse than none.
    pub format: Option<String>,
    /// The encoded image carried by the header itself.
    pub encoded: Option<String>,
    /// Set when the accumulated base64 passed the reader's ceiling; the payload
    /// is then refused undecoded and `encoded` is `None`.
    pub encoded_too_long: bool,
}

/// A fully parsed PLY header plus a view onto the data that follows.
#[derive(Clone, Debug)]
pub struct ParsedHeader<'a> {
    /// Convert file UVs to the renderer's top-left image convention.
    pub flip_uv_v: bool,
    /// Declared format.
    pub format: Format,
    /// Elements in declaration order (typically `vertex` then `face`).
    pub elements: Vec<Element>,
    /// Texture the comments describe, if any.
    pub texture: TextureComments,
    /// The raw bytes after `end_header\n`: the data section.
    pub data: &'a [u8],
    /// Whether per-corner texture coordinates are read from the faces.
    /// True from `parse`; a caller with no image sets it false.
    pub keep_corner_uvs: bool,
}

/// Parse the PLY header from `bytes`. Returns the typed header and a slice of
/// the remaining data bytes.
///
/// # Errors
/// - [`FormatError::BadSignature`] if the file does not start with `ply`.
/// - [`FormatError::Malformed`] for an unparseable header line.
/// - [`FormatError::Truncated`] if `end_header` is never found.
pub fn parse(bytes: &[u8]) -> Result<ParsedHeader<'_>, FormatError> {
    // The header is ASCII; the binary data section that follows `end_header`
    // may contain arbitrary bytes (raw floats) and must not be validated as
    // UTF-8. So: find the `end_header` line at the byte level first, split, and
    // only then parse the header portion as UTF-8.

    if !bytes.starts_with(b"ply") {
        return Err(FormatError::BadSignature {
            format: "PLY",
            offset: 0,
        });
    }

    // Scan for `end_header` at a line boundary; EOF also terminates it.
    let needle = b"\nend_header";
    let mut end_header_at: Option<usize> = None;
    let mut search_from = 0usize;
    while let Some(idx) = first_subslice(&bytes[search_from..], needle) {
        let abs = search_from + idx;
        // Verify the line really is `end_header` (followed by \n or \r\n or EOF).
        let line_start = abs + 1; // skip the leading \n byte
        let after_kw = line_start + "end_header".len();
        let terminator_ok = matches!(bytes.get(after_kw).copied(), None | Some(b'\n' | b'\r'));
        if terminator_ok {
            end_header_at = Some(line_start);
            break;
        }
        search_from = abs + 1;
    }

    let header_end_line = match end_header_at {
        Some(at) => at,
        None => {
            if bytes.starts_with(b"ply\nend_header") {
                "ply\n".len()
            } else {
                return Err(FormatError::Truncated {
                    format: "PLY",
                    expected: 0, // header terminator missing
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

    // The header slice is UTF-8; the data section may be binary.
    let header_bytes = &bytes[..header_end_line];
    let header_text = std::str::from_utf8(header_bytes).map_err(|_| FormatError::Malformed {
        format: "PLY",
        offset: 0,
        reason: "header is not valid UTF-8".to_string(),
    })?;

    let mut format: Option<Format> = None;
    let mut elements: Vec<Element> = Vec::new();
    let mut texture = TextureComments::default();
    // Same ceiling the decoder applies, so a huge payload is refused before it is copied.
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
        // Unknown header keyword: ignored rather than rejected.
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

    // Earlier native exports used top-left coordinates, including their
    // embedded image payloads. Standard external PLY files use bottom-left.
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

/// Record the texture keys of one `comment` (or `obj_info`) line.
///
/// Comments are free text, so unknown keys are ignored. The keyword match is
/// case-insensitive because the convention is: `CloudCompare`'s source notes
/// that `MeshLab` accepts only the CamelCase spelling, while other tools write
/// `texturefile`.
fn read_comment(line: &str, texture: &mut TextureComments, encoded_ceiling: usize) {
    // `comment TextureFile name.png`: the keyword is the second token.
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
        // A quoted name is the name: `comment TextureFile "atlas file.png"`.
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
        // One image spans many lines; chunks are concatenated in header order.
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

/// Parse the `format <kind> <version>` line's kind token.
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

/// Parse the `element <name> <count>` line.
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

/// Attach a parsed property to the last-declared element.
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

/// Index of the first occurrence of `needle` in `hay`.
fn first_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Parse the remainder of a `property` line into a `Property`.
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
