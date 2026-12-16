// Translucent display-only sculpt tool volume: an open cylinder shaped by the
// active tip. It never writes depth and is not pickable.

struct Camera {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    light_dir: vec3<f32>,
    point_viewport_width: f32,
    camera_pos: vec3<f32>,
    point_viewport_height: f32,
}

// Field order and padding match the Rust mirror; `action` starts at offset 88.
struct SculptToolUniform {
    model: mat4x4<f32>,
    color: vec4<f32>,
    opacity: f32,
    // 0 = cone, 1 = cylinder, 2 = knife. Not the brush tip codes of
    // sculpt_field.wgsl.
    shape: u32,
    // x = invert (0..1), y = flatten (0..1).
    action: vec2<f32>,
}

struct ClipPlane {
    normal: vec3<f32>,
    distance: f32,
    enabled: u32,
    _pad: u32,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var<uniform> tool: SculptToolUniform;
@group(2) @binding(0) var<uniform> clip: ClipPlane;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Position along the tool axis, 0 at the contact end and 1 at the far end.
    @location(2) axial: f32,
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var profile_radius = 1.0;
    var cylinder = 0.0;
    if tool.shape == 1u {
        cylinder = 1.0;
    } else if tool.shape == 2u {
        profile_radius = 0.45;
    }
    let invert = clamp(tool.action.x, 0.0, 1.0);
    let flat = clamp(tool.action.y, 0.0, 1.0);
    let z = in.position.z;
    let rising = profile_radius * (1.0 - z);
    let pressing = profile_radius * z;
    let cone = mix(rising, pressing, invert);
    let radius = max(0.012, mix(mix(cone, 1.0, cylinder), mix(profile_radius, 1.0, cylinder), flat));
    let cone_slope = mix(-profile_radius, profile_radius, invert);
    let slope = mix(mix(cone_slope, 0.0, cylinder), 0.0, flat);
    let radial = normalize(in.position.xy);
    let shaped = vec3<f32>(radial * radius, z);
    let width_scale = max(length(tool.model[0].xyz), 0.000001);
    let height_scale = max(length(tool.model[2].xyz), 0.000001);
    let shaped_normal = vec3<f32>(radial, -slope);
    let world = tool.model * vec4<f32>(shaped, 1.0);
    var out: VertexOut;
    out.clip_pos = camera.projection * camera.view * world;
    out.world_pos = world.xyz;
    let transverse_scale = max(length(tool.model[1].xyz), 0.000001);
    // Inverse-transpose for the rotated, non-uniformly scaled tool frame.
    out.normal = (tool.model * vec4<f32>(shaped_normal / vec3<f32>(
        width_scale * width_scale, transverse_scale * transverse_scale,
        height_scale * height_scale,
    ), 0.0)).xyz;
    out.axial = z;
    return out;
}

@fragment
fn fs_main(
    in: VertexOut,
) -> @location(0) vec4<f32> {
    if tool.opacity <= 0.0 {
        discard;
    }
    if clip.enabled != 0u && dot(in.world_pos, clip.normal) - clip.distance < 0.0 {
        discard;
    }

    var n = in.normal;
    let n_len = length(n);
    if !(n_len >= 0.001) || n_len > 1.0e38 {
        n = vec3<f32>(0.0, 0.0, 1.0);
    } else {
        n = normalize(n);
    }
    var view_dir = camera.camera_pos - in.world_pos;
    let view_len = length(view_dir);
    if !(view_len >= 0.001) || view_len > 1.0e38 {
        view_dir = vec3<f32>(0.0, 0.0, 1.0);
    } else {
        view_dir = normalize(view_dir);
    }
    // Hollow glass shell: fresnel drives alpha; the shell fades at both ends.
    let fresnel = pow(1.0 - abs(dot(n, view_dir)), 1.35);
    let invert = clamp(tool.action.x, 0.0, 1.0);
    let far = mix(0.7, 0.84, invert);
    let axial = smoothstep(0.0, 0.1, in.axial) * (1.0 - smoothstep(far, 1.0, in.axial));
    let alpha = tool.opacity * (0.18 + 0.82 * fresnel) * axial;
    if alpha < 0.02 {
        discard;
    }
    return vec4<f32>(tool.color.rgb, alpha);
}
