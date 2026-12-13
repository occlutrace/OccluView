// Flat fill for the cut cap, drawn in the clip plane over the mesh bounds.
// Stencil test NotEqual(0) lets only fragments inside the solid cross-section
// pass, after the back/front face passes have counted them. Vertex format:
// position only; the colour comes from a uniform.

// Shared camera layout; light_dir and camera_pos are unused here but keep the
// offsets identical to the other shaders.
struct Camera {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    light_dir: vec3<f32>,
    _pad0: f32,
    camera_pos: vec3<f32>,
    _pad1: f32,
}

@group(0) @binding(0) var<uniform> camera: Camera;

struct CapUniform {
    color: vec4<f32>,
}
@group(1) @binding(0) var<uniform> cap: CapUniform;

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = camera.projection * camera.view * vec4<f32>(position, 1.0);
    return out;
}

@fragment
fn fs_main(_in: VertexOut) -> @location(0) vec4<f32> {
    return cap.color;
}
