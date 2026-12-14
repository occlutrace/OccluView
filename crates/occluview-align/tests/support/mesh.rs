//! Synthetic mesh storage shared by the registration fixtures.

use glam::DVec3;

use occluview_align::Soup;

use super::arch;

/// One synthetic surface with per-triangle region tags.
#[derive(Clone, Debug)]
pub struct SyntheticMesh {
    pub positions: Vec<f32>,
    pub triangles: Vec<u32>,
    /// One tag per triangle: 0 band, 1 palate, 2 intaglio, 3 outer, 4 rim,
    /// 5 outlier patch, 6 outer-extent patch.
    pub region_ids: Vec<u16>,
    pub analytic_surface_id: u64,
    /// Per vertex `[theta, v]` on arches, `[u, v]` in 0..1 on primitives.
    pub parameters: Vec<[f64; 2]>,
    pub spec: Option<arch::ArchSpec>,
}

impl SyntheticMesh {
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

    /// Append `other` with shifted triangle ids; `spec` and `analytic_surface_id` stay this mesh's.
    pub fn append(&mut self, other: &Self) {
        let offset = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|i| *i + offset));
        self.parameters.extend_from_slice(&other.parameters);
        self.region_ids.extend_from_slice(&other.region_ids);
    }
}
