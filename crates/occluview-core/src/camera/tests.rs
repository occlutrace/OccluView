use glam::Vec3;

use crate::Aabb;

use super::*;

fn cube_bbox() -> Aabb {
    Aabb::from_min_max(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0))
}

mod clip;
mod focus;
mod framing;
mod input;
mod orbit;
mod orientation;
mod pan;
mod presets;
mod zoom;
