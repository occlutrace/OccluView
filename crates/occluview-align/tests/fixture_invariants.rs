//! Invariants the synthetic fixtures and operators must satisfy before they
//! stand in for scans.
mod support;

use std::collections::BTreeMap;

use glam::{DQuat, DVec3};

use occluview_align::Rigid;

use support::{arch, metrics, NoiseSpec, operators};

#[test]
fn synthetic_generator_has_measured_area_and_closed_shell() {
    let spec = arch::ArchSpec::default();
    let mesh = arch::dental_arch(&spec);
    assert!(mesh.triangles.len() / 3 < 80_000);
    assert!(mesh.area() > 100.);
    for f in [0.3, 0.5, 0.7] {
        for window in [
            operators::CropWindow::Centered,
            operators::CropWindow::OneSided,
            operators::CropWindow::TwoIslands,
        ] {
            let crop = operators::crop_by_area(&mesh, f, window);
            assert!((crop.area() / mesh.area() - f).abs() <= 0.005);
        }
    }
    let gum_spec = arch::ArchSpec {
        teeth: 0,
        ..spec.clone()
    };
    let gum = arch::dental_arch(&gum_spec);
    let shell = arch::prosthesis_shell(&gum, 2., &spec);
    let mut edges = BTreeMap::new();
    for t in shell.triangles.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            let e = edges.entry(key).or_insert((0, 0i32));
            e.0 += 1;
            e.1 += if a < b { 1 } else { -1 };
        }
    }
    assert!(
        edges.values().all(|&(count, sign)| count == 2 && sign == 0),
        "closed oriented manifold shell"
    );
    let stretched = operators::scale_geometry(&gum, 25.4);
    assert!((stretched.area() / gum.area() - 25.4f64.powi(2)).abs() < 0.001);
    for sigma_mm in [0., 0.02, 0.06] {
        let n = operators::normal_noise(
            &gum,
            NoiseSpec {
                sigma_mm,
                seed: 9,
                correlation_mm: None,
            },
        );
        for i in 0..gum.positions.len() / 3 {
            assert!(n.point(i).distance(gum.point(i)) <= 3. * sigma_mm + 1e-5);
        }
    }
    let inverted = operators::invert_winding(&mesh, false);
    assert_eq!(inverted.positions, mesh.positions);
    assert_eq!(inverted.triangles[1], mesh.triangles[2]);
    let probes = metrics::analytic_probes(&spec);
    let truth = Rigid::new(DQuat::from_rotation_x(0.4), DVec3::new(3., -2., 1.));
    assert!(metrics::probe_error(truth, truth, &probes)[0] < 1e-12);
}

#[test]
fn synthetic_support_has_independent_truth_and_operators() {
    let spec = arch::ArchSpec::default();
    let mesh = arch::dental_arch(&spec);
    let (eigenvalues, cells) = metrics::reference_information(&mesh);
    assert!(
        eigenvalues[0] >= 0.004,
        "identifiable full-arch eigenvalues: {eigenvalues:?}"
    );
    assert!(cells >= 200);
    let independent = operators::resample_density(&mesh, 1.);
    assert_ne!(independent.positions, mesh.positions);
    assert_ne!(independent.triangles, mesh.triangles);
    assert_eq!(independent.analytic_surface_id, mesh.analytic_surface_id);
    let pair = operators::density_pair(&spec);
    assert_eq!(pair[1].triangles.len(), 20 * pair[0].triangles.len());
    let gum_spec = arch::ArchSpec {
        teeth: 0,
        ..spec.clone()
    };
    let gum = arch::dental_arch(&gum_spec);
    for fraction in [0.1, 0.3] {
        let replaced = operators::outliers(&gum, fraction, 9);
        assert!((replaced.area() / gum.area() - 1.).abs() < 1e-4);
    }
    let perturbation = NoiseSpec {
        sigma_mm: 0.06,
        seed: 8,
        correlation_mm: Some(1.),
    };
    let noisy = operators::normal_noise(&gum, perturbation);
    let again = operators::normal_noise(&gum, perturbation);
    assert_eq!(noisy.positions, again.positions);
    for i in 0..gum.positions.len() / 3 {
        assert!(noisy.point(i).distance(gum.point(i)) <= 0.18 + 1e-5);
    }
    let changed = operators::change_region(&gum, 0.2, 1.);
    assert!(changed
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .zip(gum.positions.as_chunks::<3>().0)
        .any(|(a, b)| (a[2] - b[2] - 1.).abs() < 1e-6));
    let repeated = operators::repeat_patch(&gum, 2, 6.);
    assert_eq!(repeated.positions.len(), 2 * gum.positions.len());
    let shell = arch::prosthesis_shell(&gum, 2., &spec);
    let mask = operators::reference_roi(&shell, &[2]);
    assert!(mask.contains(&0) && mask.contains(&1));
    let expanded = operators::outer_extent(&shell, gum.area());
    assert!(((expanded.area() - shell.area()) / gum.area() - 10.).abs() < 1e-4);
    let twin = operators::twin_surfaces(&gum);
    assert_eq!(twin.positions.len(), 2 * gum.positions.len());
    let plane: Vec<_> = (0..128)
        .map(|i| {
            (
                DVec3::new(f64::from(i % 16), f64::from(i / 16), 0.),
                DVec3::Z,
            )
        })
        .collect();
    let eigenvalues = metrics::information_eigenvalues(&plane);
    assert!(eigenvalues.iter().filter(|&&v| v <= 1e-8).count() >= 3);
    for theta in [-1.2, 0.1, 1.4] {
        let v = 0.7;
        let (_, dt, dv) = arch::band(&spec, theta, v);
        let h = 1e-6;
        let numeric_t =
            (arch::band(&spec, theta + h, v).0 - arch::band(&spec, theta - h, v).0) / (2. * h);
        let numeric_v =
            (arch::band(&spec, theta, v + h).0 - arch::band(&spec, theta, v - h).0) / (2. * h);
        assert!(dt.distance(numeric_t) < 1e-5);
        assert!(dv.distance(numeric_v) < 1e-5);
    }
}
