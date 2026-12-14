//! Typed glTF 2.0 document for the GLB reader; animations, morph targets and sparse accessors are rejected.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Document {
    #[serde(default)]
    pub(super) extensions_required: Vec<String>,
    #[serde(default)]
    pub(super) animations: Vec<serde_json::Value>,
    #[serde(default)]
    pub(super) scenes: Vec<Scene>,
    #[serde(default)]
    pub(super) nodes: Vec<Node>,
    #[serde(default)]
    pub(super) meshes: Vec<Mesh>,
    #[serde(default)]
    pub(super) materials: Vec<serde_json::Value>,
    #[serde(default)]
    pub(super) accessors: Vec<Accessor>,
    #[serde(default)]
    pub(super) buffer_views: Vec<BufferView>,
    #[serde(default)]
    pub(super) buffers: Vec<Buffer>,
    #[serde(default)]
    pub(super) images: Vec<Image>,
    #[serde(default)]
    pub(super) textures: Vec<Texture>,
    #[serde(default)]
    pub(super) samplers: Vec<Sampler>,
    /// Index of the default scene; the reader selects scene 0 when absent.
    #[serde(default)]
    pub(super) scene: Option<usize>,
    #[serde(default)]
    pub(super) asset: Asset,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Scene {
    #[serde(default)]
    pub(super) nodes: Vec<usize>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Node {
    #[serde(default)]
    pub(super) skin: Option<usize>,
    #[serde(default)]
    pub(super) mesh: Option<usize>,
    #[serde(default)]
    pub(super) children: Vec<usize>,
    #[serde(default)]
    pub(super) name: Option<String>,
    /// When present, the reader uses this matrix and ignores translation, rotation and scale.
    #[serde(default)]
    pub(super) matrix: Option<Vec<f32>>,
    #[serde(default)]
    pub(super) translation: Option<[f32; 3]>,
    #[serde(default)]
    pub(super) rotation: Option<[f32; 4]>,
    #[serde(default)]
    pub(super) scale: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Mesh {
    #[serde(default)]
    pub(super) primitives: Vec<Primitive>,
    #[serde(default)]
    pub(super) name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Primitive {
    #[serde(default)]
    pub(super) targets: Vec<serde_json::Value>,
    #[serde(default)]
    pub(super) attributes: VertexAttributes,
    #[serde(default)]
    pub(super) indices: Option<usize>,
    #[serde(default)]
    pub(super) mode: Option<u32>,
    #[serde(default)]
    pub(super) material: Option<usize>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct VertexAttributes {
    #[serde(default, rename = "POSITION")]
    pub(super) position: Option<usize>,
    #[serde(default, rename = "NORMAL")]
    pub(super) normal: Option<usize>,
    #[serde(default, rename = "COLOR_0")]
    pub(super) color_0: Option<usize>,
    #[serde(default, rename = "TEXCOORD_0")]
    pub(super) texcoord_0: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Accessor {
    #[serde(default)]
    pub(super) sparse: Option<serde_json::Value>,
    #[serde(default)]
    pub(super) buffer_view: Option<usize>,
    #[serde(default)]
    pub(super) byte_offset: Option<usize>,
    pub(super) count: usize,
    #[serde(rename = "type")]
    pub(super) element_type: String,
    /// glTF component type; the readers accept only 5121, 5123, 5125 and 5126.
    pub(super) component_type: u32,
    #[serde(default)]
    pub(super) normalized: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BufferView {
    pub(super) buffer: usize,
    #[serde(default)]
    pub(super) byte_offset: Option<usize>,
    pub(super) byte_length: u32,
    #[serde(default)]
    pub(super) byte_stride: Option<usize>,
}

/// Only the embedded GLB BIN chunk (buffer 0, no URI) is supported.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Buffer {
    #[serde(default)]
    pub(super) uri: Option<String>,
    #[serde(default)]
    pub(super) byte_length: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Asset {
    #[serde(default)]
    pub(super) version: String,
    #[serde(default)]
    pub(super) generator: Option<String>,
}

/// Encoded PNG/JPEG bytes in a buffer view; a URI-only image is rejected.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Image {
    #[serde(default)]
    pub(super) buffer_view: Option<usize>,
    #[serde(default)]
    pub(super) mime_type: Option<String>,
    #[serde(default)]
    pub(super) uri: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Texture {
    #[serde(default)]
    pub(super) sampler: Option<usize>,
    #[serde(default)]
    pub(super) source: Option<usize>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Sampler {
    #[serde(default)]
    pub(super) mag_filter: Option<u32>,
    #[serde(default)]
    pub(super) min_filter: Option<u32>,
    #[serde(default)]
    pub(super) wrap_s: Option<u32>,
    #[serde(default)]
    pub(super) wrap_t: Option<u32>,
}
