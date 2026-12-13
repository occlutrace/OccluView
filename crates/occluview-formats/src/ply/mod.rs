//! PLY (Polygon File Format) reader.
//!
//! ASCII and binary (little- or big-endian) PLY are supported; the header
//! `format` line selects the parser. Property order, names and extra
//! properties come from the header; unknown ones are ignored.
//!
//! ```text
//! ply
//! format ascii 1.0   # or binary_little_endian 1.0 / binary_big_endian 1.0
//! element vertex <N>
//!   property float x   # property <type> <name>
//! element face <M>
//!   property list uchar int vertex_indices
//! end_header
//! ```

pub(crate) mod ascii;
pub(crate) mod binary;
mod embed;
pub mod header;
mod plan;

use crate::error::FormatError;
use occluview_core::{Mesh, MeshBuilder, MeshTexture};

/// Texture coordinates gathered from a face element's `texcoord` list.
///
/// The per-corner list is a working convention (`CloudCompare`, Agisoft and
/// `MeshLab` all write it), not a field the PLY spec defines. A vertex whose
/// corners disagree sits on a seam and the builder copies it once per
/// coordinate; the growth only pays when a picture exists, so coordinates are
/// dropped when none is found.
#[derive(Default)]
pub(crate) struct FaceTexCoords {
    flip_v: bool,
    /// Whether a picture exists for the coordinates to address.
    has_picture: bool,
    /// One coordinate per triangle corner, in the order triangles were pushed.
    corners: Vec<[f32; 2]>,
}

impl FaceTexCoords {
    pub(crate) fn new(has_picture: bool, flip_v: bool) -> Self {
        Self {
            flip_v,
            has_picture,
            corners: Vec::new(),
        }
    }

    /// Record one polygon's corner coordinates, fanned as the readers fan it.
    ///
    /// # Errors
    /// [`FormatError::Malformed`] unless the list length is exactly two per corner,
    /// including when the coordinates are being dropped.
    pub(crate) fn face(&mut self, corners: &[u32], coords: &[f32]) -> Result<(), FormatError> {
        if corners.len().checked_mul(2) != Some(coords.len()) {
            return Err(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: "face texcoord list must contain exactly two coordinates per corner"
                    .to_string(),
            });
        }
        if !self.has_picture || corners.len() < 3 {
            return Ok(());
        }
        if let Some((first, rest)) = coords.as_chunks::<2>().0.split_first() {
            for pair in rest.windows(2) {
                for uv in [*first, pair[0], pair[1]] {
                    self.corners.push(if self.flip_v {
                        crate::texture_coordinates::flip_vertical(uv)
                    } else {
                        uv
                    });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn apply(self, builder: &mut MeshBuilder) {
        if self.has_picture {
            builder.set_corner_uvs(&self.corners);
        }
    }
}

/// Read a PLY from raw bytes.
///
/// Dispatches to ASCII or binary (LE/BE) based on the header's `format` line.
/// A picture the file carries in its own header keeps the face coordinates; for
/// one that sits beside the file, read it through [`crate::read_file`].
///
/// # Errors
/// Malformed input yields [`FormatError`] instead of panicking.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// As [`read`], choosing how vertex normals are produced.
///
/// # Errors
/// See [`read`].
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(crate::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Ply,
        bytes,
        0,
    )?)?;
    read_admitted(bytes, shading, false)
}

/// Read a PLY whose memory has been admitted.
///
/// `atlas_beside` says the caller found the picture the header names, so the
/// per-corner coordinates are worth keeping even though the file itself holds
/// no image.
pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
    atlas_beside: bool,
) -> Result<Mesh, FormatError> {
    // A leading UTF-8 BOM is metadata, not content: strip it before the signature check.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut parsed = header::parse(bytes)?;
    // Whether the coordinates have a picture to address decides whether they
    // are read at all, so the header's own image is decoded first.
    let embedded = embedded_texture(&parsed.texture);
    parsed.keep_corner_uvs = atlas_beside || embedded.is_some();
    let mut mesh = match parsed.format {
        header::Format::Ascii => ascii::read_shaded(&parsed, shading)?,
        header::Format::BinaryLittleEndian => binary::read_le_shaded(&parsed, shading)?,
        header::Format::BinaryBigEndian => binary::read_be_shaded(&parsed, shading)?,
    };
    // Only a mesh with coordinates can apply an image; attaching one to a mesh
    // without them paints a single flat texel over the whole layer.
    if mesh.has_uvs() {
        if let Some(texture) = embedded {
            mesh.set_texture(texture);
        }
    }
    Ok(mesh)
}

pub(crate) fn estimate_declared_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let parsed = header::parse(bytes)?;
    let empty_vertex_rows = parsed.elements.iter().any(|element| {
        element.name == "vertex"
            && element.count > 0
            && !element
                .properties
                .iter()
                .any(|property| matches!(property, header::Property::Scalar { .. }))
    });
    if empty_vertex_rows {
        // The reader rejects a row with no scalar input before it iterates or
        // allocates from the declared count, so that count adds no peak memory.
        return Ok(0);
    }
    Ok(declared_memory_bytes(&parsed))
}

pub(crate) fn may_have_uvs(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let Ok(parsed) = header::parse(bytes) else {
        return false;
    };
    parsed.elements.iter().any(|element| {
        element.name == "vertex" && element.properties.iter().any(|property| {
            matches!(
                property,
                header::Property::Scalar { name, .. }
                    if matches!(name.as_str(), "s" | "t" | "texture_u" | "texture_v" | "tu" | "tv")
            )
        }) || element.name == "face"
            && element.properties.iter().any(|property| {
                matches!(
                    property,
                    header::Property::List { name, .. } if name == "texcoord"
                )
            })
    })
}

fn declared_memory_bytes(parsed: &header::ParsedHeader<'_>) -> u64 {
    parsed.elements.iter().fold(0_u64, |total, element| {
        let count = u64::try_from(element.count).unwrap_or(u64::MAX);
        let bytes_per_item = match element.name.as_str() {
            "vertex" => {
                size_of::<occluview_core::Vertex>().saturating_add(size_of::<Option<[f32; 2]>>())
            }
            "face" => {
                let indices = size_of::<u32>().saturating_mul(3);
                // A face with a texcoord list also pays for one duplicated vertex.
                if element.properties.iter().any(|property| {
                    matches!(
                        property,
                        header::Property::List { name, .. } if name == "texcoord"
                    )
                }) {
                    indices
                        .saturating_add(size_of::<[f32; 2]>().saturating_mul(3))
                        .saturating_add(size_of::<occluview_core::Vertex>())
                } else {
                    indices
                }
            }
            _ => 0,
        };
        total
            .saturating_add(count.saturating_mul(u64::try_from(bytes_per_item).unwrap_or(u64::MAX)))
    })
}

/// The most base64 this reader decodes from a header comment: four thirds of
/// the companion-image cap, so a header cannot make the reader allocate from
/// input length alone while the file buffer is still held.
pub(crate) fn max_encoded_bytes() -> usize {
    let bytes = usize::try_from(crate::companions::MAX_COMPANION_IMAGE_BYTES).unwrap_or(0);
    bytes / 3 * 4
}

/// Decode the texture an export carried in its own header.
///
/// A header that names a file but carries no image yields `None`: the image
/// would be beside the file, and this reader takes bytes only, so a file that
/// another process replaces mid-import cannot change what is parsed. A corrupt
/// embedded image is ignored; the geometry in the same file still opens.
fn embedded_texture(comments: &header::TextureComments) -> Option<MeshTexture> {
    if let Some(format) = comments.format.as_deref() {
        if format != "png" && format != "jpeg" {
            return None;
        }
    }
    // The header parser already refused to accumulate past the ceiling; a
    // payload that tripped it has no bytes to decode.
    if comments.encoded_too_long {
        return None;
    }
    let encoded = comments.encoded.as_deref()?;
    // A caller can build `TextureComments` without the parser, and a header may
    // carry as much text as the file holds; this second bound keeps the decode
    // inside the picture budget while the file buffer is still held.
    if encoded.len() > max_encoded_bytes() {
        return None;
    }
    let decoded = embed::decode(encoded)?;
    crate::texture_decode::decode_embedded_raster(&decoded, "PLY").ok()
}

#[cfg(test)]
mod tests;
