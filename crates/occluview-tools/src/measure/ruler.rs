//! Ruler records and the geometry that resolves them into drawable segments.
//! A ruler ends on a point, a place on an earlier ruler's line, or a perpendicular
//! foot. Readings are the 3D length and the smaller angle.

use glam::{DVec3, Vec3};

/// Base lines shorter than this have no direction.
const MIN_BASE_LENGTH_MM: f32 = 1.0e-3;

/// Sine limit between pointer ray and base line; below it places coincide on screen.
const MIN_RAY_LINE_SINE: f64 = 1.0e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RulerEnd {
    Point(Vec3),
    OnLine { base: usize, t: f32 },
    FootOn(usize),
}

/// Where a ruler ending on another ruler's line lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinePlacement {
    /// Place at parameter `t` along the base line.
    At(f32),
    /// Drop perpendicularly onto the base line.
    Perpendicular,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ruler {
    pub(super) a: Vec3,
    pub(super) end: RulerEnd,
}

/// Attachment of a ruler end to another ruler's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RulerFoot {
    /// Index of the base ruler segment.
    pub base: usize,
    /// Parameter along the base segment, near `a` at zero and `b` at one.
    pub t: f32,
    /// Whether the end was placed as a perpendicular foot.
    pub perpendicular: bool,
    /// Smaller angle between ruler and base line, in degrees; `None` without direction.
    pub angle_deg: Option<f64>,
}

/// World-space endpoints of a resolved ruler and its line attachment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RulerSegment {
    /// Ruler start point in world space.
    pub a: Vec3,
    /// Ruler end point in world space.
    pub b: Vec3,
    /// Attachment to a base ruler line, when the ruler ends on one.
    pub foot: Option<RulerFoot>,
}

impl RulerSegment {
    /// Length of the ruler in millimeters, computed in `f64`.
    pub fn distance_mm(&self) -> f64 {
        DVec3::from(self.a).distance(DVec3::from(self.b))
    }
}

/// Closest point on the infinite line with its parameter; a short line collapses to `line_a`.
fn foot_on_line(point: Vec3, line_a: Vec3, line_b: Vec3) -> (Vec3, f32) {
    let direction = line_b - line_a;
    let length_sq = direction.length_squared();
    if !length_sq.is_finite() || length_sq < MIN_BASE_LENGTH_MM * MIN_BASE_LENGTH_MM {
        return (line_a, 0.0);
    }
    let t = (point - line_a).dot(direction) / length_sq;
    (line_a + direction * t, t)
}

fn point_on_line(line_a: Vec3, line_b: Vec3, t: f32) -> Vec3 {
    let direction = line_b - line_a;
    let length_sq = direction.length_squared();
    if !length_sq.is_finite() || length_sq < MIN_BASE_LENGTH_MM * MIN_BASE_LENGTH_MM {
        return line_a;
    }
    line_a + direction * t
}

/// Place on the line nearest the ray, as a parameter along `line_a -> line_b`;
/// `None` for a degenerate line or ray, or a ray running along the line.
pub(super) fn line_place_under_ray(
    line_a: Vec3,
    line_b: Vec3,
    origin: Vec3,
    direction: Vec3,
) -> Option<f32> {
    let along = DVec3::from(line_b - line_a);
    let ray = DVec3::from(direction);
    let offset = DVec3::from(line_a - origin);
    let along_sq = along.length_squared();
    let ray_sq = ray.length_squared();
    let min_length_sq = f64::from(MIN_BASE_LENGTH_MM * MIN_BASE_LENGTH_MM);
    if !(along_sq.is_finite() && ray_sq.is_finite())
        || along_sq < min_length_sq
        || ray_sq <= f64::EPSILON
    {
        return None;
    }
    let cross_term = along.dot(ray);
    let denominator = along_sq.mul_add(ray_sq, -(cross_term * cross_term));
    let parallel_limit = MIN_RAY_LINE_SINE * MIN_RAY_LINE_SINE * along_sq * ray_sq;
    if !denominator.is_finite() || denominator <= parallel_limit {
        return None;
    }
    let t = cross_term.mul_add(ray.dot(offset), -(ray_sq * along.dot(offset))) / denominator;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a place along a ruler line is stored in the ruler's own f32"
    )]
    let t = t as f32;
    t.is_finite().then_some(t)
}

fn angle_to_line_deg(a: Vec3, b: Vec3, line_a: Vec3, line_b: Vec3) -> Option<f64> {
    let ruler = DVec3::from(a) - DVec3::from(b);
    let line = DVec3::from(line_b) - DVec3::from(line_a);
    let min_length = f64::from(MIN_BASE_LENGTH_MM);
    let ruler_length = ruler.length();
    let line_length = line.length();
    if !ruler_length.is_finite()
        || !line_length.is_finite()
        || ruler_length < min_length
        || line_length < min_length
    {
        return None;
    }
    let cosine = (ruler.dot(line).abs() / (ruler_length * line_length)).clamp(0.0, 1.0);
    Some(cosine.acos().to_degrees())
}

pub(super) fn onto_line(
    from: Vec3,
    base: &RulerSegment,
    base_index: usize,
    placement: LinePlacement,
) -> RulerSegment {
    let (end, t, perpendicular) = match placement {
        LinePlacement::At(t) => (point_on_line(base.a, base.b, t), t, false),
        LinePlacement::Perpendicular => {
            let (foot, t) = foot_on_line(from, base.a, base.b);
            (foot, t, true)
        }
    };
    RulerSegment {
        a: from,
        b: end,
        foot: Some(RulerFoot {
            base: base_index,
            t,
            perpendicular,
            angle_deg: angle_to_line_deg(from, end, base.a, base.b),
        }),
    }
}

/// Resolve every ruler in order; one forward pass sees every earlier base.
pub(super) fn resolve_rulers(rulers: &[Ruler]) -> Vec<RulerSegment> {
    let mut segments: Vec<RulerSegment> = Vec::with_capacity(rulers.len());
    for ruler in rulers {
        let (base, placement) = match ruler.end {
            RulerEnd::Point(b) => {
                segments.push(RulerSegment {
                    a: ruler.a,
                    b,
                    foot: None,
                });
                continue;
            }
            RulerEnd::OnLine { base, t } => (base, LinePlacement::At(t)),
            RulerEnd::FootOn(base) => (base, LinePlacement::Perpendicular),
        };
        let segment = match segments.get(base) {
            Some(base_segment) => onto_line(ruler.a, base_segment, base, placement),
            // Not reachable through MeasureTool; read as a zero-length ruler.
            None => RulerSegment {
                a: ruler.a,
                b: ruler.a,
                foot: None,
            },
        };
        segments.push(segment);
    }
    segments
}

#[cfg(test)]
mod tests;
