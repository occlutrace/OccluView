//! Synthetic mesh storage shared by the registration fixtures.

use glam::DVec3;

use occluview_align::Soup;

use super::arch;

/// One synthetic surface with per-triangle region tags.
#[derive(Clone, Debug)]
pub struct SyntheticMesh {
    /// Vertex coordinates as xyz triples, in millimeters.
    pub positions: Vec<f32>,
    /// Vertex ids, three per triangle.
    pub triangles: Vec<u32>,
    /// One tag per triangle: 0 band, 1 palate, 2 intaglio, 3 outer surface,
    /// 4 rim, 5 outlier patch, 6 outer-extent patch.
    pub region_ids: Vec<u16>,
    /// Identity of the analytic surface: `asymmetry_seed` for arches and
    /// 100 + kind for primitives; appended fixtures keep the first id.
    pub analytic_surface_id: u64,
    /// One parameter pair per vertex: `[theta, v]` in radians and millimeters
    /// on arches (a unitless r from 0 at the dome center to 1 at the rim on the
    /// palate), or `[u, v]` in 0..1 on primitives. Palate rim vertices reuse the
    /// band row at `v = -gum_half_width_mm` and are read as r = 1.
    pub parameters: Vec<[f64; 2]>,
    /// Analytic arch parameters, or `None` for primitives.
    pub spec: Option<arch::ArchSpec>,
}

impl SyntheticMesh {
    /// Borrowed geometry with no mask.
    pub fn soup(&self) -> Soup<'_> {
        Soup {
            positions: &self.positions,
            indices: &self.triangles,
            mask: None,
        }
    }

    /// Vertex `i` as `DVec3`; panics if out of range.
    pub fn point(&self, i: usize) -> DVec3 {
        DVec3::new(
            f64::from(self.positions[3 * i]),
            f64::from(self.positions[3 * i + 1]),
            f64::from(self.positions[3 * i + 2]),
        )
    }

    /// Total triangle area in square millimeters.
    pub fn area(&self) -> f64 {
        self.triangles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let a = self.point(t[0] as usize);
                let b = self.point(t[1] as usize);
                let c = self.point(t[2] as usize);
                (b - a).cross(c - a).length() * 0.5
            })
            .sum()
    }

    /// Append `other` with its triangle ids shifted; `spec` and `analytic_surface_id` stay this mesh's.
    pub fn append(&mut self, other: &Self) {
        let offset = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|i| *i + offset));
        self.parameters.extend_from_slice(&other.parameters);
        self.region_ids.extend_from_slice(&other.region_ids);
    }
}
