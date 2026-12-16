//! Synthetic mesh storage shared by the registration fixtures.

#![allow(
    unreachable_pub,
    reason = "integration test support modules are crate-local fixtures"
)]

use glam::DVec3;

use occluview_align::Soup;

use super::arch;

#[derive(Clone, Debug)]
pub struct SyntheticMesh {
    pub positions: Vec<f32>,
    pub triangles: Vec<u32>,
    /// One tag per triangle: 0 band, 1 palate, 2 intaglio, 3 outer, 4 rim, 5 outlier,
    /// 6 outer-extent.
    pub region_ids: Vec<u16>,
    pub analytic_surface_id: u64,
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

    pub fn point(&self, i: usize) -> DVec3 {
        DVec3::new(
            f64::from(self.positions[3 * i]),
            f64::from(self.positions[3 * i + 1]),
            f64::from(self.positions[3 * i + 2]),
        )
    }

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

    pub fn append(&mut self, other: &Self) {
        let offset = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles
            .extend(other.triangles.iter().map(|i| *i + offset));
        self.parameters.extend_from_slice(&other.parameters);
        self.region_ids.extend_from_slice(&other.region_ids);
    }
}
