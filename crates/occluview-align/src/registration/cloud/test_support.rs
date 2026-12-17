//! Test-only constructors and area lookup for registration cloud fixtures.

use glam::DVec3;

use super::{Cloud, CloudBuilder};

impl CloudBuilder {
    pub(in crate::registration) fn add_triangle(&mut self, corners: [DVec3; 3]) {
        self.add_triangle_with_normal(corners, None);
    }
}

impl Cloud {
    pub(in crate::registration) fn area(&self) -> f64 {
        self.points.iter().map(|point| point.area).sum()
    }
}
