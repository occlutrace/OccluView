//! Generalized winding number of an oriented surface: how far a point is inside it.
//!
//! The sum of the signed solid angles of all facets over 4π is 1 inside a closed solid with
//! outward normals and 0 outside. An open sheet gives +1/2 just behind it and -1/2 in front, and
//! fades to 1/4 under a straight open rim, so the number also says where an open scan ends.

use std::ops::Range;

use glam::DVec3;

/// Facets in one leaf of the tree.
const LEAF_FACETS: usize = 16;

/// Facet count above which the two halves of a cluster are built in parallel.
const PARALLEL_FACETS: usize = 8192;

/// A cluster farther than this many of its radii counts as one dipole.
const FAR_RADII: f64 = 2.0;

type Facet = [DVec3; 3];

/// Facets clustered for winding-number queries.
pub(crate) struct Winding {
    facets: Vec<Facet>,
    root: Cluster,
}

struct Cluster {
    center: DVec3,
    /// Distance from `center` to the farthest corner.
    radius: f64,
    /// Sum of the facet normals, each as long as the area of its facet.
    dipole: DVec3,
    parts: Parts,
}

enum Parts {
    Facets(Range<usize>),
    Halves(Box<[Cluster; 2]>),
}

impl Winding {
    pub(crate) fn build(mut facets: Vec<Facet>) -> Self {
        let root = Cluster::build(&mut facets, 0);
        Self { facets, root }
    }

    /// Winding number of the surface around `point`.
    pub(crate) fn at(&self, point: DVec3) -> f64 {
        self.root.solid_angle(&self.facets, point) / (4.0 * std::f64::consts::PI)
    }
}

impl Cluster {
    /// Cluster `facets`, which start at `first` in the whole list, reordering them.
    fn build(facets: &mut [Facet], first: usize) -> Self {
        let (mut dipole, mut area_sum) = (DVec3::ZERO, 0.0);
        let (mut weighted, mut plain) = (DVec3::ZERO, DVec3::ZERO);
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let mut count = 0.0;
        for facet in &*facets {
            let normal = (facet[1] - facet[0]).cross(facet[2] - facet[0]) * 0.5;
            let (area, middle) = (normal.length(), centroid(facet));
            dipole += normal;
            area_sum += area;
            weighted += middle * area;
            plain += middle;
            count += 1.0;
            (low, high) = (low.min(middle), high.max(middle));
        }
        let center = if area_sum > 0.0 {
            weighted / area_sum
        } else {
            plain / f64::max(count, 1.0)
        };
        let radius = facets
            .iter()
            .flatten()
            .map(|corner| corner.distance_squared(center))
            .fold(0.0, f64::max)
            .sqrt();

        let parts = if facets.len() <= LEAF_FACETS {
            Parts::Facets(first..first + facets.len())
        } else {
            let axis = (high - low).max_position();
            let middle = facets.len() / 2;
            facets.select_nth_unstable_by(middle, |a, b| {
                centroid(a)[axis].total_cmp(&centroid(b)[axis])
            });
            let parallel = facets.len() > PARALLEL_FACETS;
            let (left, right) = facets.split_at_mut(middle);
            let (left, right) = if parallel {
                rayon::join(
                    || Self::build(left, first),
                    || Self::build(right, first + middle),
                )
            } else {
                (Self::build(left, first), Self::build(right, first + middle))
            };
            Parts::Halves(Box::new([left, right]))
        };
        Self {
            center,
            radius,
            dipole,
            parts,
        }
    }

    fn solid_angle(&self, facets: &[Facet], point: DVec3) -> f64 {
        let offset = self.center - point;
        let distance = offset.length();
        if distance > FAR_RADII * self.radius {
            return self.dipole.dot(offset) / (distance * distance * distance);
        }
        match &self.parts {
            Parts::Facets(range) => facets
                .get(range.clone())
                .unwrap_or_default()
                .iter()
                .map(|facet| facet_solid_angle(facet, point))
                .sum(),
            Parts::Halves(halves) => halves
                .iter()
                .map(|half| half.solid_angle(facets, point))
                .sum(),
        }
    }
}

fn centroid(facet: &Facet) -> DVec3 {
    (facet[0] + facet[1] + facet[2]) / 3.0
}

/// Signed solid angle of a facet (Van Oosterom and Strackee), positive when `point` is behind
/// it; a point in the plane of the facet sees nothing.
fn facet_solid_angle(facet: &Facet, point: DVec3) -> f64 {
    let [a, b, c] = facet.map(|corner| corner - point);
    let volume = a.dot(b.cross(c));
    if volume == 0.0 {
        return 0.0;
    }
    let (la, lb, lc) = (a.length(), b.length(), c.length());
    let denominator = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
    2.0 * volume.atan2(denominator)
}

#[cfg(test)]
mod tests;
