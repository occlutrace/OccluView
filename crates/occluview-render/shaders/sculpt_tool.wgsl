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
    // 1 = Smooth's rounded dome, 0 = the mode's body profile.
    // `smooth` is reserved in WGSL; the Rust mirror names this field `smooth`.
    smoothing: f32,
    // Transverse semi-axis of the knife footprint as a share of the radius.
    knife_cross_share: f32,
    // Full-weight plateau share of the cylinder footprint.
    cylinder_plateau: f32,
    // Padding to the 112-byte uniform size; unread by the shader.
    padding_0: u32,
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
    let invert = clamp(tool.action.x, 0.0, 1.0);
    let flatten = clamp(tool.action.y, 0.0, 1.0);
    let smoothing = clamp(tool.smoothing, 0.0, 1.0);
    let y = clamp(in.position.z, 0.0, 1.0);
    let cylinder = select(f32(0.0), f32(1.0), tool.shape == 1u);
    let cross_share = max(tool.knife_cross_share, 0.0001);
    let plateau = clamp(tool.cylinder_plateau, 0.0, 1.0);
    let knife_scale = select(vec2<f32>(1.0, 1.0), vec2<f32>(cross_share, 1.0), tool.shape == 2u);

    // Ball cone/funnel, and the cylinder taper that flips with invert.
    let cone_radius = mix(1.0 - y, y, invert);
    let cone_slope = mix(-1.0, 1.0, invert);
    let cylinder_radius = mix(1.0 - 0.35 * y, 1.0 + 0.35 * y, invert);
    let cylinder_slope = mix(-0.35, 0.35, invert);
    let tapered_radius = mix(cone_radius, cylinder_radius, cylinder);
    let tapered_slope = mix(cone_slope, cylinder_slope, cylinder);

    // The flat iron keeps the tip: round for ball, a plateau taper for
    // cylinder, and the elliptical blade for knife.
    let iron_taper = 1.0 - plateau;
    let iron_cylinder = mix(1.0 - iron_taper * y, 1.0 + iron_taper * y, invert);
    let iron_cylinder_slope = mix(-iron_taper, iron_taper, invert);
    let flat_radius = mix(1.0, iron_cylinder, cylinder);
    let flat_slope = mix(0.0, iron_cylinder_slope, cylinder);

    // Smooth's dome follows the rounded falloff; the cylinder keeps its
    // plateau as a flat top.
    let dome = sqrt(max(0.0, 1.0 - y * y));
    let dome_slope = -y / max(dome, 0.05);
    let smooth_cylinder = max(dome, plateau);
    let smooth_cylinder_slope = select(f32(0.0), dome_slope, dome >= plateau);
    let smooth_radius = mix(dome, smooth_cylinder, cylinder);
    let smooth_slope = mix(dome_slope, smooth_cylinder_slope, cylinder);

    var radius = mix(tapered_radius, flat_radius, flatten);
    var slope = mix(tapered_slope, flat_slope, flatten);
    radius = mix(radius, smooth_radius, smoothing);
    slope = mix(slope, smooth_slope, smoothing);
    radius = max(radius, 0.012);
    let radial = normalize(in.position.xy);
    let shaped = vec3<f32>(radial * knife_scale * radius, y);
    let width_scale = max(length(tool.model[0].xyz), 0.000001);
    let height_scale = max(length(tool.model[2].xyz), 0.000001);
    let shaped_normal = vec3<f32>(radial / knife_scale, -slope);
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
    out.axial = y;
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
