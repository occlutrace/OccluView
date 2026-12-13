use super::*;

/// Area-weighted median of each face's second-longest edge, in millimetres, so a
/// tiny over-tessellated patch cannot prescribe the resolution of the whole
/// surface. `NaN` when no face has positive area; the caller then falls back to
/// the policy target. `verts` holds xyz triples, `tris` vertex indices.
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
        if double_area.is_finite()
            && double_area > 0.0
            && edges[1].is_finite()
            && edges[1] > 0.0
        {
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

impl SculptSession {
    /// Target edge length for a dab: the smaller of the opening surface's
    /// spacing and the policy's radius-derived target. `None` for an unusable
    /// radius.
    pub(in crate::sculpt_session::kernel) fn target_edge_mm(
        &self,
        radius: f64,
        policy: &RemeshPolicy,
    ) -> Option<f64> {
        let requested = policy.target_for_radius(radius)?;
        Some(
            if self.input_spacing_mm.is_finite() && self.input_spacing_mm > 0.0 {
                self.input_spacing_mm.min(requested)
            } else {
                requested
            },
        )
    }
}
