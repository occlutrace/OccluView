//! Section-plane geometry for the wall-thickness probe: the cut disc through a
//! probe chord and the in-slice wall measurement.

use glam::{DVec3, Vec2, Vec3};
use occluview_mesh_edit::ContourSide;
use occluview_mesh_edit::scene::{LayerSection, SceneSection};
use occluview_render::slice_view_basis;

use crate::cut::cut_manipulator::{DiscPose, MAX_DISC_RADIUS_MM, MIN_DISC_RADIUS_MM};

/// Smallest probe chord accepted for disc placement, in millimeters.
const MIN_CHORD_MM: f32 = 1.0e-4;

/// Hits closer than this are the probe's own segment, not the far wall.
const SELF_HIT_EPS_MM: f32 = 1.0e-3;

/// Disc radius multiplier per wall thickness; a domain value, not a layout step.
const RADIUS_PER_THICKNESS: f32 = 4.0_f32;

/// Cut disc whose plane contains the probe chord; `None` for a degenerate chord or
/// non-finite input.
#[must_use]
pub fn disc_pose_through_chord(entry: Vec3, exit: Vec3, scale_hint: f32) -> Option<DiscPose> {
    let chord = exit - entry;
    let chord_len_sq = chord.length_squared();
    if !entry.is_finite()
        || !chord.is_finite()
        || !scale_hint.is_finite()
        || !chord_len_sq.is_finite()
        || chord_len_sq < MIN_CHORD_MM.powi(2)
    {
        return None;
    }
    let dir = chord.normalize();
    let reference = least_parallel_axis(dir);
    let mut normal = dir.cross(reference);
    if normal.length_squared() < f32::EPSILON {
        normal = dir.any_orthonormal_vector();
    }
    let plane_normal = normal.normalize_or_zero();
    if plane_normal.length_squared() < 0.5 {
        return None;
    }
    let thickness = chord.length();
    let cap = (scale_hint * 0.5).clamp(MIN_DISC_RADIUS_MM, MAX_DISC_RADIUS_MM);
    let radius_mm = (thickness * RADIUS_PER_THICKNESS).clamp(MIN_DISC_RADIUS_MM, cap);
    Some(DiscPose {
        center: entry,
        plane_normal,
        radius_mm,
    })
}

/// The world axis least parallel to `dir`; ties resolve X < Y < Z.
fn least_parallel_axis(dir: Vec3) -> Vec3 {
    let (ax, ay, az) = (dir.x.abs(), dir.y.abs(), dir.z.abs());
    if ax <= ay && ax <= az {
        Vec3::X
    } else if ay <= az {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

/// World-space wall probe: entry and exit points with the measured thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceProbe {
    /// Point on the clicked wall where the probe starts.
    pub entry: Vec3,
    /// Point on the opposite wall where the probe ends.
    pub exit: Vec3,
    /// Wall thickness along the probe, in millimeters.
    pub thickness_mm: f32,
}

/// Wall thickness of the layer whose contour is nearest to `click_world`, measured through its
/// material in the section plane; `None` without an opposite edge or for invalid input.
/// `normal` is the normal of the plane `section` was cut with.
#[must_use]
pub fn slice_wall_thickness(
    click_world: Vec3,
    normal: Vec3,
    section: &SceneSection,
) -> Option<SliceProbe> {
    if !click_world.is_finite() || !normal.is_finite() || normal.length_squared() <= f32::EPSILON {
        return None;
    }
    // `y_axis` is `normal x x_axis`, so the left of a contour stays its left in 2D.
    let (y_axis, x_axis) = slice_view_basis(normal);
    let to_2d = |world: DVec3| -> Vec2 {
        let d = world.as_vec3() - click_world;
        Vec2::new(x_axis.dot(d), y_axis.dot(d))
    };
    let outlines: Vec<Outline> = section
        .per_layer
        .iter()
        .map(|layer| Outline::project(layer, to_2d))
        .collect();
    let probe = wall_thickness_2d(Vec2::ZERO, &outlines)?;
    let to_world = |p: Vec2| click_world + x_axis * p.x + y_axis * p.y;
    Some(SliceProbe {
        entry: to_world(probe.entry),
        exit: to_world(probe.exit),
        thickness_mm: probe.thickness_mm,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WallProbe2d {
    entry: Vec2,
    exit: Vec2,
    thickness_mm: f32,
}

/// One contour edge with the side its mesh winding puts the material on.
#[derive(Clone, Copy)]
struct Edge {
    a: Vec2,
    b: Vec2,
    material: Option<ContourSide>,
}

/// All contours of one layer in slice coordinates.
struct Outline {
    edges: Vec<Edge>,
    /// Every contour is a complete loop, so the layer has an inside.
    closed: bool,
}

impl Outline {
    fn project(layer: &LayerSection, to_2d: impl Fn(DVec3) -> Vec2) -> Self {
        let mut outline = Self {
            edges: Vec::new(),
            closed: true,
        };
        for line in &layer.polylines {
            outline.closed &= line.closed;
            let points: Vec<Vec2> = line.points.iter().map(|point| to_2d(*point)).collect();
            let closing = points.last().zip(points.first()).filter(|_| line.closed);
            let pairs = points.windows(2).map(|pair| (pair[0], pair[1]));
            for (a, b) in pairs.chain(closing.map(|(last, first)| (*last, *first))) {
                if a.is_finite() && b.is_finite() {
                    outline.edges.push(Edge {
                        a,
                        b,
                        material: line.material,
                    });
                } else {
                    outline.closed = false;
                }
            }
        }
        outline
    }

    /// Side of edge `index` the material is on. Loops decide by crossing parity, which holds
    /// for inverted meshes too; an open contour has no inside and follows the mesh winding.
    fn material_side(&self, index: usize) -> Option<ContourSide> {
        let edge = self.edges[index];
        if self.closed {
            let left = (edge.b - edge.a).perp();
            let (on_left, on_right) = self.crossings(edge.a.midpoint(edge.b), left, index);
            match (on_left % 2, on_right % 2) {
                (1, 0) => return Some(ContourSide::Left),
                (0, 1) => return Some(ContourSide::Right),
                _ => {}
            }
        }
        edge.material
    }

    /// Edges other than `skip` that the line through `origin` crosses ahead and behind. An
    /// edge owns one of its two ends, so a shared corner counts once.
    fn crossings(&self, origin: Vec2, dir: Vec2, skip: usize) -> (usize, usize) {
        let (mut ahead, mut behind) = (0, 0);
        for (index, edge) in self.edges.iter().enumerate() {
            let (from, to) = (edge.a - origin, edge.b - origin);
            let (from_side, to_side) = (dir.perp_dot(from), dir.perp_dot(to));
            if index == skip || (from_side >= 0.0) == (to_side >= 0.0) {
                continue;
            }
            let at = from.lerp(to, from_side / (from_side - to_side));
            if at.dot(dir) > 0.0 {
                ahead += 1;
            } else {
                behind += 1;
            }
        }
        (ahead, behind)
    }
}

/// Snap `click` to the nearest edge of any layer and measure across that layer's material;
/// `None` without an opposite edge.
fn wall_thickness_2d(click: Vec2, outlines: &[Outline]) -> Option<WallProbe2d> {
    if !click.is_finite() {
        return None;
    }
    let (_, outline, index, entry) = outlines
        .iter()
        .filter_map(|outline| {
            let (distance_sq, index, point) = nearest_edge_point(click, &outline.edges)?;
            Some((distance_sq, outline, index, point))
        })
        .min_by(|left, right| left.0.total_cmp(&right.0))?;
    let edge = outline.edges[index];
    let left = (edge.b - edge.a).normalize_or_zero().perp();
    if left.length_squared() < 0.5 {
        return None;
    }
    let inward = match outline.material_side(index)? {
        ContourSide::Left => left,
        ContourSide::Right => -left,
    };
    let thickness_mm = nearest_ray_crossing(entry, inward, &outline.edges, index)?;
    Some(WallProbe2d {
        entry,
        exit: entry + inward * thickness_mm,
        thickness_mm,
    })
}

/// Squared distance, index and point of the edge nearest to `click`.
fn nearest_edge_point(click: Vec2, edges: &[Edge]) -> Option<(f32, usize, Vec2)> {
    let mut best: Option<(f32, usize, Vec2)> = None;
    for (index, &Edge { a, b, .. }) in edges.iter().enumerate() {
        if (b - a).length_squared() <= MIN_CHORD_MM.powi(2) {
            continue;
        }
        let (t, dist_sq) = occluview_geometry::closest_param_on_segment_2d(click, a, b);
        let point = a + (b - a) * t;
        if best.is_none_or(|(best_dist, _, _)| dist_sq < best_dist) {
            best = Some((dist_sq, index, point));
        }
    }
    best
}

/// Nearest `t > SELF_HIT_EPS_MM` where the ray crosses another edge; `dir` is unit.
fn nearest_ray_crossing(origin: Vec2, dir: Vec2, edges: &[Edge], skip_index: usize) -> Option<f32> {
    let mut nearest: Option<f32> = None;
    for (index, &Edge { a: p, b: q, .. }) in edges.iter().enumerate() {
        if index == skip_index {
            continue;
        }
        if (q - p).length_squared() <= MIN_CHORD_MM.powi(2) {
            continue;
        }
        let Some(t) = ray_segment_t(origin, dir, p, q) else {
            continue;
        };
        if t > SELF_HIT_EPS_MM && nearest.is_none_or(|best| t < best) {
            nearest = Some(t);
        }
    }
    nearest
}

/// Ray parameter `t` where the ray meets the segment; `None` on parallel or miss.
fn ray_segment_t(origin: Vec2, dir: Vec2, seg_a: Vec2, seg_b: Vec2) -> Option<f32> {
    let edge = seg_b - seg_a;
    let denom = cross_2d(dir, edge);
    if denom.abs() <= f32::EPSILON {
        return None;
    }
    let to_start = seg_a - origin;
    let ray_t = cross_2d(to_start, edge) / denom;
    let edge_s = cross_2d(to_start, dir) / denom;
    if !ray_t.is_finite() || !(0.0..=1.0).contains(&edge_s) {
        return None;
    }
    Some(ray_t)
}

fn cross_2d(u: Vec2, v: Vec2) -> f32 {
    u.x * v.y - u.y * v.x
}

#[cfg(test)]
mod tests;
