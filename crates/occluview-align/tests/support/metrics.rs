//! Independent reference metrics and result pose checks, after Gelfand et al. (2003),
//! <https://pixl.cs.princeton.edu/pubs/Gelfand_2003_GSS/stabicp.pdf>.

use glam::{DMat3, DVec3};

use occluview_align::{AlignmentSearchResult, Rigid};

use crate::support::arch::{self, ArchSpec};
use crate::support::mesh::SyntheticMesh;

/// Pose error as `[degrees, millimeters]`.
pub fn pose_error(estimated: Rigid, truth: Rigid) -> [f64; 2] {
    [
        2. * estimated
            .rotation
            .dot(truth.rotation)
            .abs()
            .clamp(0., 1.)
            .acos()
            .to_degrees(),
        estimated.translation.distance(truth.translation),
    ]
}

/// Panics unless the result holds one to five finite proper rigid candidates.
pub fn assert_well_formed(result: &AlignmentSearchResult) {
    assert!((1..=5).contains(&result.candidates.len()));
    for c in &result.candidates {
        assert!(c.pose.is_finite());
        assert!((c.pose.rotation.length() - 1.).abs() <= 1e-12);
        assert!((DMat3::from_quat(c.pose.rotation).determinant() - 1.).abs() <= 1e-10);
    }
}

/// Probe error as `[rms, max]` in millimeters; empty input returns zeros.
pub fn probe_error(estimated: Rigid, truth: Rigid, probes: &[DVec3]) -> [f64; 2] {
    let mut squared = 0.;
    let mut max = 0f64;
    for &p in probes {
        let d = estimated.apply(p).distance(truth.apply(p));
        squared += d * d;
        max = max.max(d);
    }
    [(squared / probes.len().max(1) as f64).sqrt(), max]
}

/// Probe positions computed from `spec` alone on the analytic band surface;
/// the probes are not fed to search.
pub fn analytic_probes(spec: &ArchSpec) -> Vec<DVec3> {
    (0..1024)
        .map(|i| {
            let theta = spec.theta_range[0]
                + (spec.theta_range[1] - spec.theta_range[0]) * (f64::from(i) + 0.5) / 1024.;
            let v = -spec.gum_half_width_mm
                + 2. * spec.gum_half_width_mm * (f64::from(i * 73 % 1024) + 0.5) / 1024.;
            arch::band(spec, theta, v).0
        })
        .collect()
}

/// Unit-weight information eigenvalues for point/normal pairs, ascending.
pub fn information_eigenvalues(pairs: &[(DVec3, DVec3)]) -> [f64; 6] {
    weighted_information(&pairs.iter().map(|&(p, n)| (p, n, 1.)).collect::<Vec<_>>())
}

/// Six ascending eigenvalues of the weighted point/normal information matrix:
/// weights normalize by their sum, torque by the RMS radius about the centroid,
/// and empty input gives zeros. Slots are not individual degrees of freedom.
#[expect(
    clippy::many_single_char_names,
    clippy::needless_range_loop,
    reason = "fixed Jacobi matrix row and pivot indices follow conventional algebra"
)]
fn weighted_information(pairs: &[(DVec3, DVec3, f64)]) -> [f64; 6] {
    let weight = pairs
        .iter()
        .map(|p| p.2)
        .sum::<f64>()
        .max(f64::MIN_POSITIVE);
    let center = pairs.iter().map(|p| p.0 * p.2).sum::<DVec3>() / weight;
    let radius = (pairs
        .iter()
        .map(|p| p.0.distance_squared(center) * p.2)
        .sum::<f64>()
        / weight)
        .sqrt()
        .max(1e-12);
    let mut h = [[0.; 6]; 6];
    for &(p, n, w) in pairs {
        let torque = (p - center).cross(n) / radius;
        let row = [torque.x, torque.y, torque.z, n.x, n.y, n.z];
        for i in 0..6 {
            for j in 0..6 {
                h[i][j] += row[i] * row[j] * w / weight;
            }
        }
    }
    for _ in 0..128 {
        let mut largest = 0.;
        let mut pivot = (0, 1);
        for (i, row) in h.iter().enumerate() {
            for (j, v) in row.iter().enumerate().skip(i + 1) {
                if v.abs() > largest {
                    largest = v.abs();
                    pivot = (i, j);
                }
            }
        }
        if largest < 1e-14 {
            break;
        }
        let (p, q) = pivot;
        let phi = 0.5 * (2. * h[p][q]).atan2(h[q][q] - h[p][p]);
        let (s, c) = phi.sin_cos();
        let pp = c * c * h[p][p] - 2. * s * c * h[p][q] + s * s * h[q][q];
        let qq = s * s * h[p][p] + 2. * s * c * h[p][q] + c * c * h[q][q];
        for i in 0..6 {
            if i != p && i != q {
                let a = h[i][p];
                let b = h[i][q];
                h[i][p] = c * a - s * b;
                h[p][i] = h[i][p];
                h[i][q] = s * a + c * b;
                h[q][i] = h[i][q];
            }
        }
        h[p][p] = pp;
        h[q][q] = qq;
        h[p][q] = 0.;
        h[q][p] = 0.;
    }
    let mut values = std::array::from_fn(|i| h[i][i]);
    values.sort_by(f64::total_cmp);
    values
}

/// Area-weighted information eigenvalues of the analytic surface sampled by
/// `mesh`, evaluated at each triangle's mean parameter (region 1 reads negative
/// `v` as `r = 1`), and the count of integer-millimeter cells those points hit;
/// panics if `mesh.spec` is `None`.
#[expect(clippy::unwrap_used)] // requires the analytic spec
pub fn reference_information(mesh: &SyntheticMesh) -> ([f64; 6], usize) {
    let spec = mesh.spec.as_ref().unwrap();
    let mut cells = std::collections::BTreeSet::new();
    let pairs: Vec<_> = mesh
        .triangles
        .as_chunks::<3>()
        .0
        .iter()
        .zip(&mesh.region_ids)
        .map(|(t, &region)| {
            let points = t.map(|i| mesh.point(i as usize));
            let area = (points[1] - points[0])
                .cross(points[2] - points[0])
                .length()
                * 0.5;
            let uv = t.map(|i| {
                let mut uv = mesh.parameters[i as usize];
                if region == 1 && uv[1] < 0. {
                    uv[1] = 1.;
                }
                uv
            });
            let uv = [
                (uv[0][0] + uv[1][0] + uv[2][0]) / 3.,
                (uv[0][1] + uv[1][1] + uv[2][1]) / 3.,
            ];
            let (p, dt, dv) = if region == 0 {
                arch::band(spec, uv[0], uv[1])
            } else {
                arch::palate(spec, uv[0], uv[1])
            };
            let n = dt.cross(dv).normalize_or_zero();
            cells.insert(p.floor().to_array().map(|x| x as i64));
            (p, n, area)
        })
        .collect();
    (weighted_information(&pairs), cells.len())
}
