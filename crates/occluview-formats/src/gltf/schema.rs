//! Typed glTF 2.0 document, limited to what the GLB reader can decode.
//!
//! Field names are camelCase as in the spec. Unsupported features are kept as
//! opaque values so the reader can refuse them with a specific error.

#![allow(clippy::missing_docs_in_private_items)]

use serde::{Deserialize, Serialize};

/// Root glTF document.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Extensions without which the asset cannot be interpreted correctly.
    #[serde(default)]
    pub extensions_required: Vec<String>,
    /// Animation data; animated poses are unsupported by the static reader.
    #[serde(default)]
    pub animations: Vec<serde_json::Value>,
    /// All scenes in the file.
    #[serde(default)]
    pub scenes: Vec<Scene>,
    /// All nodes.
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// All meshes (a node references one by index).
    #[serde(default)]
    pub meshes: Vec<Mesh>,
    /// Materials parsed opaquely; the reader inspects PBR base-color texture links.
    #[serde(default)]
    pub materials: Vec<serde_json::Value>,
    /// Accessors describe how to interpret buffer-view bytes.
    #[serde(default)]
    pub accessors: Vec<Accessor>,
    /// Buffer views: slices into a buffer.
    #[serde(default)]
    pub buffer_views: Vec<BufferView>,
    /// Buffers. Only the embedded GLB BIN chunk (buffer 0, no URI) is supported.
    #[serde(default)]
    pub buffers: Vec<Buffer>,
    /// Image sources: encoded PNG/JPEG bytes in a buffer view.
    #[serde(default)]
    pub images: Vec<Image>,
    /// Textures: pair a sampler + an image source.
    #[serde(default)]
    pub textures: Vec<Texture>,
    /// Samplers: filtering/wrapping parameters.
    #[serde(default)]
    pub samplers: Vec<Sampler>,
    /// Index of the default scene; absent means 0.
    #[serde(default)]
    pub scene: Option<usize>,
    /// Asset metadata.
    #[serde(default)]
    pub asset: Asset,
}

/// A scene: the set of root nodes to render.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    /// Root node indices.
    #[serde(default)]
    pub nodes: Vec<usize>,
}

/// A node in the scene graph.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// Skin deformation is unsupported by the static reader.
    #[serde(default)]
    pub skin: Option<usize>,
    /// Mesh index referenced by this node, if any.
    #[serde(default)]
    pub mesh: Option<usize>,
    /// Child node indices.
    #[serde(default)]
    pub children: Vec<usize>,
    /// Optional display name.
    #[serde(default)]
    pub name: Option<String>,
    /// Optional 4x4 matrix. When present, glTF ignores separate TRS fields.
    #[serde(default)]
    pub matrix: Option<Vec<f32>>,
    /// Optional translation.
    #[serde(default)]
    pub translation: Option<[f32; 3]>,
    /// Optional rotation quaternion.
    #[serde(default)]
    pub rotation: Option<[f32; 4]>,
    /// Optional scale.
    #[serde(default)]
    pub scale: Option<[f32; 3]>,
}

/// A mesh: one or more primitives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    /// Geometry primitives.
    #[serde(default)]
    pub primitives: Vec<Primitive>,
    /// Optional display name.
    #[serde(default)]
    pub name: Option<String>,
}

/// A primitive: one drawable (vertices + optional indices).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Primitive {
    /// Morph targets cannot be discarded when importing source geometry.
    #[serde(default)]
    pub targets: Vec<serde_json::Value>,
    /// Vertex attributes (`POSITION`, `NORMAL`, `COLOR_0`, ...).
    #[serde(default)]
    pub attributes: VertexAttributes,
    /// Optional index accessor.
    #[serde(default)]
    pub indices: Option<usize>,
    /// Rendering mode. The reader accepts 4 (triangles) only.
    #[serde(default)]
    pub mode: Option<u32>,
    /// Optional material index used for texture selection.
    #[serde(default)]
    pub material: Option<usize>,
}

/// Vertex attributes referenced by a primitive. Morph targets are not
/// represented here.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VertexAttributes {
    /// POSITION accessor index (FLOAT VEC3).
    #[serde(default, rename = "POSITION")]
    pub position: Option<usize>,
    /// NORMAL accessor index (FLOAT VEC3).
    #[serde(default, rename = "NORMAL")]
    pub normal: Option<usize>,
    /// `COLOR_0` accessor index (FLOAT or `UNSIGNED_BYTE` VEC3/VEC4).
    #[serde(default, rename = "COLOR_0")]
    pub color_0: Option<usize>,
    /// `TEXCOORD_0` accessor index used for textured meshes.
    #[serde(default, rename = "TEXCOORD_0")]
    pub texcoord_0: Option<usize>,
}

/// An accessor: typed view over a buffer view's bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessor {
    /// Sparse accessors are unsupported; a non-empty value is a read error.
    #[serde(default)]
    pub sparse: Option<serde_json::Value>,
    /// Buffer-view index; absent means 0.
    #[serde(default)]
    pub buffer_view: usize,
    /// Byte offset within the buffer view.
    #[serde(default)]
    pub byte_offset: Option<usize>,
    /// Number of elements.
    pub count: usize,
    /// Element type (`SCALAR`, `VEC2`, `VEC3`, `VEC4`).
    #[serde(rename = "type")]
    pub element_type: String,
    /// Component type. The readers accept 5121, 5123, 5125 and 5126.
    pub component_type: u32,
    /// Whether integer components are normalized to 0..1.
    #[serde(default)]
    pub normalized: Option<bool>,
}

/// A buffer view: a byte slice into a buffer, with optional stride.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferView {
    /// Buffer index. Only 0 (the embedded GLB BIN chunk) is accepted.
    pub buffer: usize,
    /// Byte offset within the buffer.
    #[serde(default)]
    pub byte_offset: Option<usize>,
    /// Length in bytes.
    pub byte_length: u32,
    /// Byte stride between elements (for interleaved layouts).
    #[serde(default)]
    pub byte_stride: Option<usize>,
}

/// A buffer. Only the embedded GLB BIN chunk (buffer 0, no URI) is supported.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Buffer {
    /// Optional URI. A buffer with a URI is rejected when it is read.
    #[serde(default)]
    pub uri: Option<String>,
    /// Declared length in bytes.
    #[serde(default)]
    pub byte_length: u32,
}

/// Asset metadata. The reader does not validate `version`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    /// glTF version string (e.g. `"2.0"`).
    #[serde(default)]
    pub version: String,
    /// Optional generator identifier.
    #[serde(default)]
    pub generator: Option<String>,
}

/// An image source. Decoded only from `bufferView` bytes; an image with only a
/// `uri` is rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    /// Buffer-view index containing the encoded image bytes.
    #[serde(default)]
    pub buffer_view: Option<usize>,
    /// MIME type (`"image/jpeg"` or `"image/png"`).
    #[serde(default)]
    pub mime_type: Option<String>,
    /// External URI. Never read; `bufferView` is required instead.
    #[serde(default)]
    pub uri: Option<String>,
}

/// A texture: pairs a sampler with an image source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Texture {
    /// Optional sampler index. Filtering and wrapping are not applied.
    #[serde(default)]
    pub sampler: Option<usize>,
    /// Image source index.
    #[serde(default)]
    pub source: Option<usize>,
}

/// Sampler declaration. Parsed but not applied; the viewer uses its own
/// sampling.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sampler {
    /// Magnification filter (9728 = nearest, 9729 = linear).
    #[serde(default)]
    pub mag_filter: Option<u32>,
    /// Minification filter.
    #[serde(default)]
    pub min_filter: Option<u32>,
    /// Wrap S (10497 = repeat, 33071 = clamp, 33648 = mirror).
    #[serde(default)]
    pub wrap_s: Option<u32>,
    /// Wrap T.
    #[serde(default)]
    pub wrap_t: Option<u32>,
}
