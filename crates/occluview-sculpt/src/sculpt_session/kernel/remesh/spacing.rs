//! Area-weighted median of each face's second-longest edge, giving input spacing in millimeters.
//! Triangle corners must be in range; returns NaN when no face has positive finite area.

use glam::DVec3;

/// Area-weighted median of each face's second-longest edge, in millimeters.
/// `verts` is interleaved xyz, every `tris` corner must be in range; `NaN` when
/// no face has positive finite area.
pub(in crate::sculpt_session) fn input_spacing_mm(verts: &[f32], tris: &[u32]) -> f64 {
    let point = |v: u32| {
        let i = v as usize * 3;
        DVec3::new(verts[i] as f64, verts[i + 1] as f64, verts[i + 2] as f64)
    };
    let mut samples = Vec::with_capacity(tris.len() / 3);
    let mut area_sum = 0.0;
    for face in tris.as_chunks::<3>().0 {
        let p = [point(face[0]), point(face[1]), point(face[2])];
        let double_area = (p[1] - p[0]).cross(p[2] - p[0]).length();
        let mut edges = [
            (p[1] - p[0]).length(),
            (p[2] - p[1]).length(),
            (p[0] - p[2]).length(),
        ];
        edges.sort_by(f64::total_cmp);
        if double_area.is_finite() && double_area > 0.0 && edges[1].is_finite() && edges[1] > 0.0 {
            samples.push((edges[1], double_area));
            area_sum += double_area;
        }
    }
    samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut area = 0.0;
    for (length, weight) in samples {
        area += weight;
        if area >= area_sum * 0.5 {
            return length;
        }
    }
    f64::NAN
}
