//! PLY reader: ASCII, binary little-endian, and binary big-endian.
//!
//! A valid `png` or `jpeg` `OccluViewTextureBase64` payload in the header is
//! decoded and attached when the mesh has texture coordinates. Face `texcoord`
//! lists are kept only when an image is available.

pub(crate) mod ascii;
pub(crate) mod binary;
mod base64;
pub mod header;
mod plan;

use occluview_core::{Mesh, MeshBuilder, MeshTexture};

use crate::error::FormatError;

/// Per-corner texture coordinates from a face's `texcoord` list.
#[derive(Default)]
pub(crate) struct FaceTexCoords {
    flip_v: bool,
    keep_corners: bool,
    corners: Vec<[f32; 2]>,
}

impl FaceTexCoords {
    pub(crate) fn new(keep_corners: bool, flip_v: bool) -> Self {
        Self {
            flip_v,
            keep_corners,
            corners: Vec::new(),
        }
    }

    /// Record one polygon's corner coordinates; fails unless two coordinates per corner.
    /// Fewer than three corners, or a loader that drops corner UVs, records nothing.
    pub(crate) fn face(&mut self, corners: &[u32], coords: &[f32]) -> Result<(), FormatError> {
        if corners.len().checked_mul(2) != Some(coords.len()) {
            return Err(FormatError::Malformed {
                format: "PLY",
                offset: 0,
                reason: "face texcoord list must contain exactly two coordinates per corner"
                    .to_string(),
            });
        }
        if !self.keep_corners || corners.len() < 3 {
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
        if self.keep_corners {
            builder.set_corner_uvs(&self.corners);
        }
    }
}

/// Read a PLY into a mesh, reconstructing normals.
///
/// # Errors
/// [`FormatError`] on a bad signature, malformed or truncated data, a memory estimate above the budget, or a mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read a PLY with the requested normal handling.
///
/// # Errors
/// [`FormatError`] on a bad signature, malformed or truncated data, a memory estimate above the budget, or a mesh build failure.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::memory::check_estimate(crate::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Ply,
        bytes,
        0,
    )?)?;
    read_admitted(bytes, shading, false)
}

/// Read bytes whose memory the caller has admitted; `atlas_beside` keeps face
/// `texcoord` lists because a texture beside the file may be attached.
pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
    atlas_beside: bool,
) -> Result<Mesh, FormatError> {
    // A leading UTF-8 BOM is metadata, not content: strip it before the signature check.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let mut parsed = header::parse(bytes)?;
    let embedded = embedded_texture(&parsed.texture);
    parsed.keep_corner_uvs = atlas_beside || embedded.is_some();
    let mut mesh = match parsed.format {
        header::Format::Ascii => ascii::read_shaded(&parsed, shading)?,
        header::Format::BinaryLittleEndian => binary::read_le_shaded(&parsed, shading)?,
        header::Format::BinaryBigEndian => binary::read_be_shaded(&parsed, shading)?,
    };
    if mesh.has_uvs() {
        if let Some(texture) = embedded {
            mesh.set_texture(texture);
        }
    }
    Ok(mesh)
}

/// Estimated retained bytes for the declared vertex and face rows; zero when a
/// vertex element declares rows but no scalar property.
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
        return Ok(0);
    }
    Ok(declared_memory_bytes(&parsed))
}

/// Whether the header declares vertex texture coordinates or a face `texcoord` list.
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

/// Most base64 text a header may carry: the companion-image cap converted to
/// base64 characters.
pub(crate) fn max_encoded_bytes() -> usize {
    let bytes = usize::try_from(crate::companions::MAX_COMPANION_IMAGE_BYTES).unwrap_or(0);
    bytes / 3 * 4
}

/// Decode the texture an export carried in its own header.
fn embedded_texture(comments: &header::TextureComments) -> Option<MeshTexture> {
    if let Some(format) = comments.format.as_deref() {
        if format != "png" && format != "jpeg" {
            return None;
        }
    }
    if comments.encoded_too_long {
        return None;
    }
    let encoded = comments.encoded.as_deref()?;
    // A caller can build `TextureComments` directly, so bound the decode again.
    if encoded.len() > max_encoded_bytes() {
        return None;
    }
    let decoded = base64::decode(encoded)?;
    crate::texture_decode::decode_embedded_raster(&decoded, "PLY").ok()
}

#[cfg(test)]
mod tests;
