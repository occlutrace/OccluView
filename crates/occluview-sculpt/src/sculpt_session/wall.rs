//! Triangle-grid ray caster for the Remove wall reserve.

use glam::DVec3;

/// Ray-origin lift along the ray, in mm, added back to the measured distance.
const SELF_SKIN_MM: f64 = 0.02;

const GOLDEN_ANGLE_RAD: f64 = 2.399_963_229_728_653;

/// Minimum cosine between a face normal and the inward ray to count as an opposing wall.
const OPPOSING_WALL_COS: f64 = 0.5;

const PROBE_CELL_MM: f64 = 0.3;

const MAX_PROBE_CELLS: f64 = 16_000_000.0;

const MAX_TRIANGLE_CELLS: u64 = 1024;

const MAX_GRID_ENTRIES: u64 = 16_000_000;

fn reference_bounds(verts: &[f32]) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &[x, y, z] in verts.as_chunks::<3>().0 {
        let point = DVec3::new(f64::from(x), f64::from(y), f64::from(z));
        if point.is_finite() {
            lo = lo.min(point);
            hi = hi.max(point);
        }
    }
    if lo.x.is_finite() {
        (lo, hi)
    } else {
        (DVec3::ZERO, DVec3::ZERO)
    }
}

fn ray_hit_exit(orig: DVec3, dir: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<(f64, bool)> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if (-1e-12..=1e-12).contains(&det) {
        return None;
    }
    let inv = 1.0 / det;
    let s = orig - a;
    let u = s.dot(p) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-9).then_some((t, det < 0.0))
}

pub(super) struct WallProbe {
    verts: Vec<f32>,
    tris: Vec<u32>,
    max_mm: f64,
    n_rays: usize,
    cone_rad: f64,
    cell_size: f64,
    origin: DVec3,
    dimensions: (i32, i32, i32),
    cell_offsets: Vec<u32>,
    cell_triangles: Vec<u32>,
    spilled_triangles: Vec<u32>,
}

#[derive(Clone, Copy)]
struct ProbeGrid {
    origin: DVec3,
    dimensions: (i32, i32, i32),
    cell_size: f64,
}

impl ProbeGrid {
    fn cell_count(&self) -> usize {
        self.dimensions.0 as usize * self.dimensions.1 as usize * self.dimensions.2 as usize
    }

    fn cell_index(&self, x: i32, y: i32, z: i32) -> usize {
        (x as usize * self.dimensions.1 as usize + y as usize) * self.dimensions.2 as usize
            + z as usize
    }

    fn span_for(&self, tri_lo: DVec3, tri_hi: DVec3) -> ((i32, i32, i32), (i32, i32, i32)) {
        (
            (
                (((tri_lo.x - self.origin.x) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.0 - 1),
                (((tri_lo.y - self.origin.y) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.1 - 1),
                (((tri_lo.z - self.origin.z) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.2 - 1),
            ),
            (
                (((tri_hi.x - self.origin.x) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.0 - 1),
                (((tri_hi.y - self.origin.y) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.1 - 1),
                (((tri_hi.z - self.origin.z) / self.cell_size).floor() as i32)
                    .clamp(0, self.dimensions.2 - 1),
            ),
        )
    }
}

struct RayProbe {
    origin: DVec3,
    dir: DVec3,
    inward: DVec3,
}

struct RayBest {
    distance: f64,
    opposes: bool,
}

fn probe_point(verts: &[f32], vertex: usize) -> DVec3 {
    let offset = vertex * 3;
    DVec3::new(
        verts[offset] as f64,
        verts[offset + 1] as f64,
        verts[offset + 2] as f64,
    )
}

fn probe_grid(verts: &[f32]) -> ProbeGrid {
    let (mut lo, hi) = reference_bounds(verts);
    let span = hi - lo;
    let mut cell = PROBE_CELL_MM;
    while (span.x / cell + 3.0) * (span.y / cell + 3.0) * (span.z / cell + 3.0) > MAX_PROBE_CELLS {
        cell *= 1.25;
    }
    lo -= DVec3::splat(cell);
    let dimensions = (
        (((hi.x - lo.x) / cell).floor() as i32) + 2,
        (((hi.y - lo.y) / cell).floor() as i32) + 2,
        (((hi.z - lo.z) / cell).floor() as i32) + 2,
    );
    ProbeGrid {
        origin: lo,
        dimensions,
        cell_size: cell,
    }
}

fn triangle_spans(
    verts: &[f32],
    tris: &[u32],
    grid: &ProbeGrid,
) -> Vec<Option<((i32, i32, i32), (i32, i32, i32))>> {
    let vertex_count = verts.len() / 3;
    let mut spans = Vec::with_capacity(tris.len() / 3);
    for triangle in 0..tris.len() / 3 {
        let indices = &tris[triangle * 3..triangle * 3 + 3];
        if indices.iter().any(|&index| index as usize >= vertex_count) {
            spans.push(None);
            continue;
        }
        let (a, b, c) = (
            probe_point(verts, indices[0] as usize),
            probe_point(verts, indices[1] as usize),
            probe_point(verts, indices[2] as usize),
        );
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            spans.push(None);
            continue;
        }
        spans.push(Some(grid.span_for(a.min(b).min(c), a.max(b).max(c))));
    }
    spans
}

fn span_cells(from: (i32, i32, i32), to: (i32, i32, i32)) -> u64 {
    (to.0 - from.0 + 1) as u64 * (to.1 - from.1 + 1) as u64 * (to.2 - from.2 + 1) as u64
}

fn build_cell_grid(
    spans: &[Option<((i32, i32, i32), (i32, i32, i32))>],
    grid: &ProbeGrid,
) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let cell_count = grid.cell_count();
    let mut counts = vec![0u32; cell_count + 1];
    let mut spilled_triangles = Vec::new();
    let mut placements = 0u64;
    for (triangle, span) in spans.iter().enumerate() {
        let Some((from, to)) = *span else {
            continue;
        };
        let cells = span_cells(from, to);
        if cells > MAX_TRIANGLE_CELLS || placements + cells > MAX_GRID_ENTRIES {
            spilled_triangles.push(triangle as u32);
            continue;
        }
        placements += cells;
        for x in from.0..=to.0 {
            for y in from.1..=to.1 {
                for z in from.2..=to.2 {
                    counts[grid.cell_index(x, y, z) + 1] += 1;
                }
            }
        }
    }
    for index in 0..cell_count {
        counts[index + 1] += counts[index];
    }
    let mut cursor = counts.clone();
    let mut cell_triangles = vec![0u32; counts[cell_count] as usize];
    placements = 0;
    for (triangle, span) in spans.iter().enumerate() {
        let Some((from, to)) = *span else {
            continue;
        };
        let cells = span_cells(from, to);
        if cells > MAX_TRIANGLE_CELLS || placements + cells > MAX_GRID_ENTRIES {
            continue;
        }
        placements += cells;
        for x in from.0..=to.0 {
            for y in from.1..=to.1 {
                for z in from.2..=to.2 {
                    let slot = grid.cell_index(x, y, z);
                    cell_triangles[cursor[slot] as usize] = triangle as u32;
                    cursor[slot] += 1;
                }
            }
        }
    }
    (counts, cell_triangles, spilled_triangles)
}

impl WallProbe {
    pub(super) fn new(
        verts: Vec<f32>,
        tris: Vec<u32>,
        max_mm: f64,
        n_rays: usize,
        cone_deg: f64,
    ) -> Self {
        let grid = probe_grid(&verts);
        let spans = triangle_spans(&verts, &tris, &grid);
        let (cell_offsets, cell_triangles, spilled_triangles) = build_cell_grid(&spans, &grid);
        Self {
            verts,
            tris,
            max_mm: max_mm.max(0.0),
            n_rays: n_rays.max(1),
            cone_rad: cone_deg.to_radians(),
            cell_size: grid.cell_size,
            origin: grid.origin,
            dimensions: grid.dimensions,
            cell_offsets,
            cell_triangles,
            spilled_triangles,
        }
    }

    fn point(&self, vertex: usize) -> DVec3 {
        let offset = vertex * 3;
        DVec3::new(
            self.verts[offset] as f64,
            self.verts[offset + 1] as f64,
            self.verts[offset + 2] as f64,
        )
    }

    fn cell_range(&self, x: i32, y: i32, z: i32) -> &[u32] {
        if x < 0
            || y < 0
            || z < 0
            || x >= self.dimensions.0
            || y >= self.dimensions.1
            || z >= self.dimensions.2
        {
            return &[];
        }
        let index = (x as usize * self.dimensions.1 as usize + y as usize)
            * self.dimensions.2 as usize
            + z as usize;
        &self.cell_triangles
            [self.cell_offsets[index] as usize..self.cell_offsets[index + 1] as usize]
    }

    fn cone_ray(&self, inward: DVec3, u: DVec3, w: DVec3, ray: usize) -> (DVec3, f64) {
        let fraction = if self.n_rays > 1 {
            ray as f64 / (self.n_rays - 1) as f64
        } else {
            0.0
        };
        let angle = self.cone_rad * fraction.sqrt();
        let azimuth = ray as f64 * GOLDEN_ANGLE_RAD;
        let (sin, cos) = (angle.sin(), angle.cos());
        (
            inward * cos + u * (azimuth.cos() * sin) + w * (azimuth.sin() * sin),
            cos,
        )
    }

    /// Nearest opposing exit within `reach`; a nearer non-opposing exit suppresses any wall.
    fn cast(&self, origin: DVec3, dir: DVec3, inward: DVec3, reach: f64) -> Option<f64> {
        let rel = origin - self.origin;
        let mut cell_at = (
            (rel.x / self.cell_size).floor() as i32,
            (rel.y / self.cell_size).floor() as i32,
            (rel.z / self.cell_size).floor() as i32,
        );
        let axis = |position: f64, direction: f64, index: i32| -> (i32, f64, f64) {
            if direction > 0.0 {
                let boundary = (index + 1) as f64 * self.cell_size;
                (
                    1,
                    (boundary - position) / direction,
                    self.cell_size / direction,
                )
            } else if direction < 0.0 {
                let boundary = index as f64 * self.cell_size;
                (
                    -1,
                    (boundary - position) / direction,
                    -self.cell_size / direction,
                )
            } else {
                (0, f64::INFINITY, f64::INFINITY)
            }
        };
        let (step_x, mut next_x, delta_x) = axis(rel.x, dir.x, cell_at.0);
        let (step_y, mut next_y, delta_y) = axis(rel.y, dir.y, cell_at.1);
        let (step_z, mut next_z, delta_z) = axis(rel.z, dir.z, cell_at.2);
        let probe = RayProbe {
            origin,
            dir,
            inward,
        };
        let mut best = RayBest {
            distance: f64::INFINITY,
            opposes: false,
        };
        for &triangle in &self.spilled_triangles {
            self.test_face(&probe, triangle, &mut best);
        }
        let mut enter = 0.0;
        while enter <= reach && enter <= best.distance {
            for &triangle in self.cell_range(cell_at.0, cell_at.1, cell_at.2) {
                self.test_face(&probe, triangle, &mut best);
            }
            if next_x <= next_y && next_x <= next_z {
                enter = next_x;
                next_x += delta_x;
                cell_at.0 += step_x;
            } else if next_y <= next_z {
                enter = next_y;
                next_y += delta_y;
                cell_at.1 += step_y;
            } else {
                enter = next_z;
                next_z += delta_z;
                cell_at.2 += step_z;
            }
            if !enter.is_finite() {
                break;
            }
        }
        (best.distance <= reach && best.opposes).then_some(best.distance)
    }

    fn test_face(&self, probe: &RayProbe, triangle: u32, best: &mut RayBest) {
        let offset = triangle as usize * 3;
        let (a, b, c) = (
            self.point(self.tris[offset] as usize),
            self.point(self.tris[offset + 1] as usize),
            self.point(self.tris[offset + 2] as usize),
        );
        if let Some((distance, exits)) = ray_hit_exit(probe.origin, probe.dir, a, b, c)
            && exits
            && distance < best.distance
        {
            best.distance = distance;
            let normal = (b - a).cross(c - a);
            best.opposes = normal.length() > 0.0
                && normal.dot(probe.inward) >= OPPOSING_WALL_COS * normal.length();
        }
    }

    fn cone_frame(inward: DVec3) -> (DVec3, DVec3) {
        let helper = if inward.x.abs() < 0.9 {
            DVec3::X
        } else {
            DVec3::Y
        };
        let u = inward.cross(helper).normalize_or_zero();
        let w = inward.cross(u).normalize_or_zero();
        (u, w)
    }

    /// Upper-median wall thickness in mm; `max_mm` for a zero normal or too few hits.
    pub(super) fn thickness_at_pose(&self, origin: DVec3, normal: DVec3) -> f32 {
        let length = normal.length();
        if length < 1e-12 {
            return self.max_mm as f32;
        }
        let inward = -normal / length;
        let (u, w) = Self::cone_frame(inward);
        let mut hits = Vec::with_capacity(self.n_rays);
        let needed = self.n_rays.div_ceil(2);
        for ray in 0..self.n_rays {
            if hits.len() + (self.n_rays - ray) < needed {
                break;
            }
            let (dir, cosine) = self.cone_ray(inward, u, w, ray);
            let ray_origin = origin + dir * SELF_SKIN_MM;
            if let Some(distance) = self.cast(ray_origin, dir, inward, self.max_mm) {
                hits.push(((distance + SELF_SKIN_MM) * cosine.abs()).min(self.max_mm));
            }
        }
        if hits.len() * 2 >= self.n_rays {
            hits.sort_by(f64::total_cmp);
            hits[hits.len() / 2] as f32
        } else {
            self.max_mm as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cone_frame_matches_the_donor_basis_for_irregular_normals() {
        for inward in [
            DVec3::new(0.31, -0.71, 0.63).normalize(),
            DVec3::new(0.94, 0.2, -0.27).normalize(),
        ] {
            let helper = if inward.x.abs() < 0.9 {
                DVec3::X
            } else {
                DVec3::Y
            };
            let expected_u = inward.cross(helper).normalize();
            let expected_w = inward.cross(expected_u).normalize();
            let (u, w) = WallProbe::cone_frame(inward);
            assert_eq!(u, expected_u);
            assert_eq!(w, expected_w);
            assert!(u.dot(w).abs() < 1e-12);
            assert!(inward.dot(u).abs() < 1e-12);
            assert!(inward.dot(w).abs() < 1e-12);
        }
    }

    #[test]
    fn broad_wall_faces_stay_out_of_the_grid_and_still_measure() {
        let verts = vec![
            -10.0, -10.0, 0.0, 10.0, -10.0, 0.0, 0.0, 10.0, 0.0, -10.0, -10.0, -1.0, 0.0, 10.0,
            -1.0, 10.0, -10.0, -1.0,
        ];
        let probe = WallProbe::new(verts, vec![0, 1, 2, 3, 4, 5], 10.0, 8, 30.0);
        assert!(probe.cell_triangles.len() <= 4_096);
        let wall = probe.thickness_at_pose(DVec3::ZERO, DVec3::Z);
        assert!(
            (wall - 1.0).abs() < 0.05,
            "spilled faces must still bound a wall, got {wall}"
        );
    }
}
