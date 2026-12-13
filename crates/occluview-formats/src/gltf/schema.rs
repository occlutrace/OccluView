//! Typed glTF 2.0 document, limited to what the GLB reader can decode.
//! Field names are camelCase; unsupported features stay opaque so the reader can reject them.

#![allow(clippy::missing_docs_in_private_items)]

use serde::{Deserialize, Serialize};

/// Root glTF document.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[serde(default)]
    pub extensions_required: Vec<String>,
    /// Unsupported by the static reader.
    #[serde(default)]
    pub animations: Vec<serde_json::Value>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub meshes: Vec<Mesh>,
    /// Opaque; the reader inspects base-colour texture links.
    #[serde(default)]
    pub materials: Vec<serde_json::Value>,
    #[serde(default)]
    pub accessors: Vec<Accessor>,
    #[serde(default)]
    pub buffer_views: Vec<BufferView>,
    /// Only the embedded GLB BIN chunk (buffer 0, no URI) is supported.
    #[serde(default)]
    pub buffers: Vec<Buffer>,
    #[serde(default)]
    pub images: Vec<Image>,
    #[serde(default)]
    pub textures: Vec<Texture>,
    #[serde(default)]
    pub samplers: Vec<Sampler>,
    /// Index of the default scene; absent means 0.
    #[serde(default)]
    pub scene: Option<usize>,
    #[serde(default)]
    pub asset: Asset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub nodes: Vec<usize>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// Unsupported by the static reader.
    #[serde(default)]
    pub skin: Option<usize>,
    #[serde(default)]
    pub mesh: Option<usize>,
    #[serde(default)]
    pub children: Vec<usize>,
    #[serde(default)]
    pub name: Option<String>,
    /// When present, glTF ignores the separate TRS fields.
    #[serde(default)]
    pub matrix: Option<Vec<f32>>,
    #[serde(default)]
    pub translation: Option<[f32; 3]>,
    #[serde(default)]
    pub rotation: Option<[f32; 4]>,
    #[serde(default)]
    pub scale: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    #[serde(default)]
    pub primitives: Vec<Primitive>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Primitive {
    /// Morph targets are unsupported.
    #[serde(default)]
    pub targets: Vec<serde_json::Value>,
    #[serde(default)]
    pub attributes: VertexAttributes,
    #[serde(default)]
    pub indices: Option<usize>,
    /// The reader accepts 4 (triangles) only.
    #[serde(default)]
    pub mode: Option<u32>,
    #[serde(default)]
    pub material: Option<usize>,
}

/// Vertex attributes referenced by a primitive.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VertexAttributes {
    #[serde(default, rename = "POSITION")]
    pub position: Option<usize>,
    #[serde(default, rename = "NORMAL")]
    pub normal: Option<usize>,
    #[serde(default, rename = "COLOR_0")]
    pub color_0: Option<usize>,
    #[serde(default, rename = "TEXCOORD_0")]
    pub texcoord_0: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accessor {
    /// Unsupported; a non-empty value is a read error.
    #[serde(default)]
    pub sparse: Option<serde_json::Value>,
    #[serde(default)]
    pub buffer_view: usize,
    #[serde(default)]
    pub byte_offset: Option<usize>,
    pub count: usize,
    #[serde(rename = "type")]
    pub element_type: String,
    /// Readers accept 5121, 5123, 5125 and 5126.
    pub component_type: u32,
    #[serde(default)]
    pub normalized: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferView {
    /// Only 0 (the embedded GLB BIN chunk) is accepted.
    pub buffer: usize,
    #[serde(default)]
    pub byte_offset: Option<usize>,
    pub byte_length: u32,
    #[serde(default)]
    pub byte_stride: Option<usize>,
}

/// A buffer. Only the embedded GLB BIN chunk (buffer 0, no URI) is supported.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Buffer {
    /// A buffer with a URI is rejected when read.
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub byte_length: u32,
}

/// Asset metadata. `version` is not validated.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub generator: Option<String>,
}

/// Encoded PNG/JPEG bytes in a buffer view; an image with only a `uri` is rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    #[serde(default)]
    pub buffer_view: Option<usize>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Texture {
    /// Filtering and wrapping are not applied.
    #[serde(default)]
    pub sampler: Option<usize>,
    #[serde(default)]
    pub source: Option<usize>,
}

/// Parsed but not applied; the viewer uses its own sampling.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sampler {
    #[serde(default)]
    pub mag_filter: Option<u32>,
    #[serde(default)]
    pub min_filter: Option<u32>,
    #[serde(default)]
    pub wrap_s: Option<u32>,
    #[serde(default)]
    pub wrap_t: Option<u32>,
}
