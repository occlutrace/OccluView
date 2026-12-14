//! Analytic dental-arch surfaces with exact derivatives and normals.

use glam::DVec3;

use super::super::Rng;

/// Analytic arch parameters. `theta_range` is radians; lengths are millimeters.
#[derive(Clone, Debug)]
pub struct ArchSpec {
    /// Semi-axis along x, in millimeters.
    pub a_mm: f64,
    /// Semi-axis along y, in millimeters.
    pub b_mm: f64,
    /// Angular span of the arch, in radians.
    pub theta_range: [f64; 2],
    /// Half-width of the band across the arch, in millimeters.
    pub gum_half_width_mm: f64,
    /// Tooth-crest height scale, in millimeters.
    pub crest_mm: f64,
    /// Palate dome depth at its center, in millimeters; a nonpositive depth
    /// builds the band alone.
    pub palate_mm: f64,
    /// Number of tooth bumps along the band; zero leaves the band without teeth.
    pub teeth: usize,
    /// Seed of the per-tooth center and height jitter; `dental_arch` also uses
    /// it as the mesh's `analytic_surface_id`.
    pub asymmetry_seed: u64,
    /// Requested cells along theta and v; `dental_arch` clamps them.
    pub grid: [usize; 2],
    /// Reverse triangle order and the analytic normal.
    pub winding: bool,
    /// Interior parameter jitter for independently remeshed scans.
    pub remesh_offset: f64,
}

impl Default for ArchSpec {
    fn default() -> Self {
        Self {
            a_mm: 25.,
            b_mm: 31.,
            theta_range: [-2.1, 2.1],
            gum_half_width_mm: 4.,
            crest_mm: 2.,
            palate_mm: 3.,
            teeth: 14,
            asymmetry_seed: 1,
            grid: [160, 40],
            winding: false,
            remesh_offset: 0.,
        }
    }
}

/// Point and its theta and v partial derivatives on the gum/tooth band, in mm.
pub fn band(spec: &ArchSpec, theta: f64, v: f64) -> (DVec3, DVec3, DVec3) {
    let phase = 0.2;
    let mut z = spec.crest_mm * (0.85 * theta).cos() - 0.1 * v * v
        + 0.65 * (2.3 * theta + phase).sin()
        + 0.08 * v * (1.7 * theta).cos();
    let mut zt = -0.85 * spec.crest_mm * (0.85 * theta).sin()
        + 0.65 * 2.3 * (2.3 * theta + phase).cos()
        - 0.08 * 1.7 * v * (1.7 * theta).sin();
    let mut zv = -0.2 * v + 0.08 * (1.7 * theta).cos();
    let mut rng = Rng(spec.asymmetry_seed);
    for i in 0..spec.teeth {
        let center = -1.75
            + 3.5 * i as f64 / (spec.teeth.saturating_sub(1).max(1)) as f64
            + (rng.uniform() * 2. - 1.) * 0.03;
        let h = 3.5 + 1.5 * rng.uniform();
        let dt = theta - center;
        let e = h * (-(dt / 0.09).powi(4) - (v / 1.4).powi(4)).exp();
        let modulate = 1. + 0.15 * (3. * v).cos() + 0.12 * (28. * dt).sin();
        z += e * modulate;
        zt += e * (-4. * dt.powi(3) / 0.09f64.powi(4) * modulate + 0.12 * 28. * (28. * dt).cos());
        zv += e * (-4. * v.powi(3) / 1.4f64.powi(4) * modulate - 0.15 * 3. * (3. * v).sin());
    }
    (
        DVec3::new(
            (spec.a_mm + v) * theta.sin(),
            (spec.b_mm + v) * theta.cos(),
            z,
        ),
        DVec3::new(
            (spec.a_mm + v) * theta.cos(),
            -(spec.b_mm + v) * theta.sin(),
            zt,
        ),
        DVec3::new(theta.sin(), theta.cos(), zv),
    )
}

/// Point and theta/r partials on the elliptical palate dome, in mm. At `r = 1`
/// the point and theta partial equal [`band`] at `v = -gum_half_width_mm`.
pub fn palate(spec: &ArchSpec, theta: f64, r: f64) -> (DVec3, DVec3, DVec3) {
    let (rim, dt, _) = band(spec, theta, -spec.gum_half_width_mm);
    let z = r * rim.z - spec.palate_mm * (1. - r * r) + 0.6 * r * (1. - r) * (3. * theta).sin();
    (
        DVec3::new(r * rim.x, r * rim.y, z),
        DVec3::new(
            r * dt.x,
            r * dt.y,
            r * dt.z + 1.8 * r * (1. - r) * (3. * theta).cos(),
        ),
        DVec3::new(
            rim.x,
            rim.y,
            rim.z + 2. * spec.palate_mm * r + 0.6 * (1. - 2. * r) * (3. * theta).sin(),
        ),
    )
}

/// Surface normal at `uv`, normalized; zero where the surface is degenerate.
/// Region 0 is the band and every other region is read as the palate. A
/// negative `v` becomes r = 1 and the sign is flipped, both for region 1 only;
/// `spec.winding` flips the result.
pub fn analytic_normal(spec: &ArchSpec, uv: [f64; 2], region: u16) -> DVec3 {
    let mut uv = uv;
    if region == 1 && uv[1] < 0. {
        uv[1] = 1.;
    }
    let (_, dt, dv) = if region == 0 {
        band(spec, uv[0], uv[1])
    } else {
        palate(spec, uv[0], uv[1])
    };
    let n = dt.cross(dv).normalize_or_zero();
    let n = if region == 1 { -n } else { n };
    if spec.winding {
        -n
    } else {
        n
    }
}
