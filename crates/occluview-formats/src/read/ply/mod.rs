//! PLY reader: ASCII and binary (little- and big-endian), including header textures and face
//! `texcoord` lists.

mod ascii;
mod base64;
mod binary;
pub mod header;
mod plan;

use occluview_core::{Mesh, MeshBuilder, MeshTexture};

use crate::error::FormatError;
use crate::support::polygon::FaceTriangulator;

use header::Element;

struct FaceTexCoords {
    flip_v: bool,
    keep_corners: bool,
    corners: Vec<[f32; 2]>,
}

impl FaceTexCoords {
    fn new(keep_corners: bool, flip_v: bool) -> Self {
        Self {
            flip_v,
            keep_corners,
            corners: Vec::new(),
        }
    }

    fn face(
        &mut self,
        corners: &[u32],
        coords: &[f32],
        triangles: &[[usize; 3]],
    ) -> Result<(), FormatError> {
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
        let uvs = coords.as_chunks::<2>().0;
        for &[a, b, c] in triangles {
            for corner in [a, b, c] {
                let uv = uvs[corner];
                self.corners.push(if self.flip_v {
                    crate::support::texture_coordinates::flip_vertical(uv)
                } else {
                    uv
                });
            }
        }
        Ok(())
    }

    fn apply(self, builder: &mut MeshBuilder) {
        if self.keep_corners {
            builder.set_corner_uvs(&self.corners);
        }
    }
}

/// Destination of face rows: triangulated at once when the vertices are already read, buffered
/// until every element is read when the header puts the faces first.
struct FaceSink {
    format: &'static str,
    deferred: bool,
    triangulator: FaceTriangulator,
    corners: Vec<u32>,
    coords: Vec<f32>,
    rows: Vec<FaceRow>,
}

struct FaceRow {
    corners: usize,
    coords: Option<usize>,
    offset: usize,
}

/// Face rows and their corner texcoords travel together.
struct Faces {
    sink: FaceSink,
    uvs: FaceTexCoords,
}

impl Faces {
    fn new(elements: &[Element], format: &'static str, keep_corners: bool, flip_v: bool) -> Self {
        Self {
            sink: FaceSink::new(elements, format),
            uvs: FaceTexCoords::new(keep_corners, flip_v),
        }
    }

    /// Takes one face row; `coords` is `None` when the file has no face texcoord list.
    fn push_face(
        &mut self,
        builder: &mut MeshBuilder,
        corners: &[u32],
        coords: Option<&[f32]>,
        offset: usize,
    ) -> Result<(), FormatError> {
        if self.sink.deferred {
            self.sink.corners.extend_from_slice(corners);
            self.sink
                .coords
                .extend_from_slice(coords.unwrap_or_default());
            self.sink.rows.push(FaceRow {
                corners: corners.len(),
                coords: coords.map(<[f32]>::len),
                offset,
            });
            return Ok(());
        }
        self.sink
            .triangulator
            .push_face(builder, corners, self.sink.format, offset)?;
        coords.map_or(Ok(()), |coords| {
            self.uvs
                .face(corners, coords, self.sink.triangulator.triangles())
        })
    }

    /// Triangulates the buffered rows in file order.
    fn finish(&mut self, builder: &mut MeshBuilder) -> Result<(), FormatError> {
        self.sink.deferred = false;
        let all_corners = std::mem::take(&mut self.sink.corners);
        let all_coords = std::mem::take(&mut self.sink.coords);
        let (mut corners, mut coords) = (all_corners.as_slice(), all_coords.as_slice());
        for row in std::mem::take(&mut self.sink.rows) {
            let (face, rest) = corners.split_at(row.corners);
            corners = rest;
            let face_coords = row.coords.map(|count| {
                let (own, rest) = coords.split_at(count);
                coords = rest;
                own
            });
            self.push_face(builder, face, face_coords, row.offset)?;
        }
        Ok(())
    }

    fn apply(self, builder: &mut MeshBuilder) {
        self.uvs.apply(builder);
    }
}

impl FaceSink {
    fn new(elements: &[Element], format: &'static str) -> Self {
        let position = |name: &str| elements.iter().position(|element| element.name == name);
        Self {
            format,
            deferred: position("face") < position("vertex"),
            triangulator: FaceTriangulator::default(),
            corners: Vec::new(),
            coords: Vec::new(),
            rows: Vec::new(),
        }
    }
}

/// Read a PLY into a mesh, reconstructing normals.
///
/// # Errors
/// [`FormatError`] on a bad signature, malformed or truncated data, an over-budget estimate, or
/// a mesh build failure.
pub fn read(bytes: &[u8]) -> Result<Mesh, FormatError> {
    read_shaded(bytes, crate::MeshShading::Reconstructed)
}

/// Read a PLY with the requested normal handling.
///
/// # Errors
/// [`FormatError`] on a bad signature, malformed or truncated data, an over-budget estimate, or
/// a mesh build failure.
pub fn read_shaded(bytes: &[u8], shading: crate::MeshShading) -> Result<Mesh, FormatError> {
    crate::support::memory::check_estimate(crate::support::memory::estimate_file_peak_bytes(
        crate::probe::FormatKind::Ply,
        bytes,
        0,
    )?)?;
    read_admitted(bytes, shading, false)
}

/// Read bytes whose memory the caller admitted; `atlas_beside` or an embedded texture keeps face
/// `texcoord` lists.
pub(crate) fn read_admitted(
    bytes: &[u8],
    shading: crate::MeshShading,
    atlas_beside: bool,
) -> Result<Mesh, FormatError> {
    let mut parsed = header::parse(bytes)?;
    let embedded = if header_has_uvs(&parsed) {
        embedded_texture(&parsed.texture)
    } else {
        None
    };
    parsed.keep_corner_uvs = atlas_beside || embedded.is_some();
    let mut mesh = match parsed.format {
        header::Format::Ascii => ascii::read_shaded(&parsed, shading)?,
        header::Format::BinaryLittleEndian => binary::read_le_shaded(&parsed, shading)?,
        header::Format::BinaryBigEndian => binary::read_be_shaded(&parsed, shading)?,
    };
    if mesh.has_uvs()
        && let Some(texture) = embedded
    {
        mesh.set_texture(texture);
    }
    Ok(mesh)
}

pub(crate) fn estimate_declared_bytes(bytes: &[u8]) -> Result<u64, FormatError> {
    let parsed = header::parse(bytes)?;
    let deferred = deferred_face_memory_bytes(&parsed);
    Ok(declared_memory_bytes(&parsed).saturating_add(deferred))
}

fn deferred_face_memory_bytes(parsed: &header::ParsedHeader<'_>) -> u64 {
    let face_position = parsed
        .elements
        .iter()
        .position(|element| element.name == "face");
    let vertex_position = parsed
        .elements
        .iter()
        .position(|element| element.name == "vertex");
    if face_position >= vertex_position {
        return 0;
    }
    let declared_faces = parsed
        .elements
        .iter()
        .filter(|element| element.name == "face")
        .fold(0_usize, |total, element| {
            total.saturating_add(element.count)
        });
    let row_bytes = crate::support::memory::vec_capacity_for_pushes::<FaceRow>(declared_faces)
        .saturating_mul(size_of::<FaceRow>());
    let has_buffered_values = parsed.elements.iter().any(|element| {
        element.name == "face"
            && element.properties.iter().any(|property| {
                matches!(
                    property,
                    header::Property::List { name, .. }
                        if name == "vertex_indices" || name == "texcoord"
                )
            })
    });
    let value_bytes = if has_buffered_values {
        // Each buffered value needs at least one source byte and a growing Vec can double.
        parsed
            .data
            .len()
            .saturating_mul(2)
            .saturating_mul(size_of::<u32>())
    } else {
        0
    };
    u64::try_from(row_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(u64::try_from(value_bytes).unwrap_or(u64::MAX))
}

pub(crate) fn may_have_uvs(bytes: &[u8]) -> bool {
    let Ok(parsed) = header::parse(bytes) else {
        return false;
    };
    header_has_uvs(&parsed)
}

fn header_has_uvs(parsed: &header::ParsedHeader<'_>) -> bool {
    parsed.elements.iter().any(|element| {
        element.name == "vertex"
            && element.properties.iter().any(|property| {
                matches!(
                    property,
                    header::Property::Scalar { name, .. }
                        if plan::uv_axis(name).is_some()
                )
            })
            || element.name == "face"
                && element.properties.iter().any(|property| {
                    matches!(
                        property,
                        header::Property::List { name, .. } if name == "texcoord"
                    )
                })
    })
}

/// Bytes held by a `Vec<T>` after pushing `items` values one at a time.
fn capacity_bytes<T>(items: usize) -> u64 {
    let capacity = crate::support::memory::vec_capacity_for_pushes::<T>(items);
    u64::try_from(capacity)
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::try_from(size_of::<T>()).unwrap_or(u64::MAX))
}

fn declared_memory_bytes(parsed: &header::ParsedHeader<'_>) -> u64 {
    parsed.elements.iter().fold(0_u64, |total, element| {
        let bytes = match element.name.as_str() {
            "vertex" => {
                let has_scalar = element
                    .properties
                    .iter()
                    .any(|property| matches!(property, header::Property::Scalar { .. }));
                if element.count > 0 && !has_scalar {
                    0
                } else {
                    capacity_bytes::<occluview_core::Vertex>(element.count)
                        .saturating_add(capacity_bytes::<Option<[f32; 2]>>(element.count))
                }
            }
            "face" => {
                let indices = capacity_bytes::<u32>(element.count.saturating_mul(3));
                if element.properties.iter().any(|property| {
                    matches!(
                        property,
                        header::Property::List { name, .. } if name == "texcoord"
                    )
                }) {
                    indices
                        .saturating_add(capacity_bytes::<[f32; 2]>(element.count.saturating_mul(3)))
                        .saturating_add(capacity_bytes::<occluview_core::Vertex>(element.count))
                } else {
                    indices
                }
            }
            _ => 0,
        };
        total.saturating_add(bytes)
    })
}

fn max_encoded_bytes() -> usize {
    let bytes = usize::try_from(crate::support::companions::MAX_COMPANION_IMAGE_BYTES).unwrap_or(0);
    bytes.div_ceil(3).saturating_mul(4)
}

fn embedded_texture(comments: &header::TextureComments) -> Option<MeshTexture> {
    if let Some(format) = comments.format.as_deref()
        && format != "png"
        && format != "jpeg"
    {
        return None;
    }
    if comments.encoded_too_long {
        return None;
    }
    let encoded = comments.encoded.as_deref()?;
    if encoded.len() > max_encoded_bytes() {
        return None;
    }
    let decoded = base64::decode(encoded)?;
    crate::support::texture_decode::decode_embedded_raster(&decoded, "PLY").ok()
}

#[cfg(test)]
mod tests;
