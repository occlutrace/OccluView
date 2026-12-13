    use super::*;
    use glam::{DVec3, Vec3};

    #[test]
    fn repeated_section_segments_contract_regression() {
        let pos = [[-1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, -1.0, 0.0]];
        let plane = SectionPlane::new(Vec3::X, 0.0).unwrap();
        let once = plane_section(&pos, &[0, 1, 2], plane);
        for indices in [[0, 1, 2, 0, 1, 2], [0, 1, 2, 2, 1, 0], [2, 1, 0, 0, 1, 2]] {
            let repeated = plane_section(&pos, &indices, plane);
            assert_eq!(repeated, once, "duplicate faces cannot close an open line");
        }
    }

    /// Closed UV sphere of `radius` about the origin.
    fn uv_sphere(radius: f64, nlat: usize, nlon: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut pos = Vec::new();
        for a in 0..=nlat {
            let lat = std::f64::consts::PI * (a as f64 / nlat as f64);
            for o in 0..nlon {
                let lon = 2.0 * std::f64::consts::PI * (o as f64 / nlon as f64);
                pos.push([
                    (radius * lat.sin() * lon.cos()) as f32,
                    (radius * lat.sin() * lon.sin()) as f32,
                    (radius * lat.cos()) as f32,
                ]);
            }
        }
        let mut idx = Vec::new();
        for a in 0..nlat {
            for o in 0..nlon {
                let o2 = (o + 1) % nlon;
                let p00 = (a * nlon + o) as u32;
                let p01 = (a * nlon + o2) as u32;
                let p10 = ((a + 1) * nlon + o) as u32;
                let p11 = ((a + 1) * nlon + o2) as u32;
                idx.extend_from_slice(&[p00, p10, p11, p00, p11, p01]);
            }
        }
        (pos, idx)
    }

    /// Squared distance from `p` to triangle `abc` (Ericson closest-point).
    #[allow(clippy::many_single_char_names)] // p/a/b/c + barycentric d1..d6 are the standard notation
    fn tri_dist_sq(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> f64 {
        let ab = b - a;
        let ac = c - a;
        let ap = p - a;
        let d1 = ab.dot(ap);
        let d2 = ac.dot(ap);
        if d1 <= 0.0 && d2 <= 0.0 {
            return ap.length_squared();
        }
        let bp = p - b;
        let d3 = ab.dot(bp);
        let d4 = ac.dot(bp);
        if d3 >= 0.0 && d4 <= d3 {
            return bp.length_squared();
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            let v = d1 / (d1 - d3);
            return (a + ab * v - p).length_squared();
        }
        let cp = p - c;
        let d5 = ab.dot(cp);
        let d6 = ac.dot(cp);
        if d6 >= 0.0 && d5 <= d6 {
            return cp.length_squared();
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            let w = d2 / (d2 - d6);
            return (a + ac * w - p).length_squared();
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
            return (b + (c - b) * w - p).length_squared();
        }
        let denom = 1.0 / (va + vb + vc);
        (a + ab * (vb * denom) + ac * (vc * denom) - p).length_squared()
    }

    fn nearest_surface_dist(p: DVec3, pos: &[[f32; 3]], idx: &[u32]) -> f64 {
        let d = |i: u32| {
            let v = pos[i as usize];
            DVec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))
        };
        idx.as_chunks::<3>()
            .0
            .iter()
            .map(|t| tri_dist_sq(p, d(t[0]), d(t[1]), d(t[2])))
            .fold(f64::INFINITY, f64::min)
            .sqrt()
    }

    /// Contour points lie on the plane to 1e-9 and on the input surface.
    #[test]
    fn contour_points_lie_on_the_plane_and_on_the_surface() {
        let (pos, idx) = uv_sphere(10.0, 40, 56);
        let planes = [
            (Vec3::X, 0.0_f32),
            (Vec3::new(0.5, 0.5, 0.707).normalize(), 3.0),
            (Vec3::Z, 7.0),
            (Vec3::new(0.2, -0.9, 0.3).normalize(), -4.0),
        ];
        for (n, dist) in planes {
            let plane = SectionPlane::new(n, dist).expect("unit normal");
            let normal = n.as_dvec3();
            let offset = f64::from(dist);
            let result = plane_section(&pos, &idx, plane);
            assert!(!result.polylines.is_empty(), "expected a contour for {n:?}");
            for line in &result.polylines {
                for &p in &line.points {
                    // On the plane, well inside the 1e-9 tolerance.
                    assert!(
                        (normal.dot(p) - offset).abs() <= 1.0e-9,
                        "off-plane: {}",
                        (normal.dot(p) - offset).abs()
                    );
                    // On the surface (nearest triangle) to sub-micron in mm.
                    assert!(
                        nearest_surface_dist(p, &pos, &idx) < 1.0e-6,
                        "off-surface at {p:?}"
                    );
                }
            }
        }
    }

    /// Coplanar faces emit no segments; crossing neighbours supply the edges.
    #[test]
    fn coplanar_face_on_the_plane_emits_nothing() {
        let pos = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let indices = vec![0, 1, 2, 0, 2, 3];
        let result = plane_section(&pos, &indices, SectionPlane::new(Vec3::Z, 0.0).unwrap());
        assert!(result.polylines.is_empty());
    }

    #[test]
    fn duplicated_face_is_bounded_and_terminates() {
        let pos = vec![[-1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, -1.0, 0.0]];
        let plane = SectionPlane::new(Vec3::X, 0.0).unwrap();
        let once = plane_section(&pos, &[0, 1, 2], plane);
        let twice = plane_section(&pos, &[0, 1, 2, 0, 1, 2], plane);
        assert_eq!(once.polylines.len(), 1);
        // The doubled edge welds to the same two nodes; output stays bounded.
        assert!(twice.polylines.len() <= 1);
        for line in &twice.polylines {
            assert!(line.points.len() <= 2);
        }
    }

    /// Coordinates spanning nine orders of magnitude (1e-3 to 1e6) stay on the
    /// plane to an f32-scaled tolerance.
    #[test]
    fn giant_and_tiny_coordinates_stay_on_plane() {
        let (base, idx) = uv_sphere(1.0, 24, 32);
        for scale in [1.0e-3_f32, 1.0, 1.0e6] {
            let pos: Vec<[f32; 3]> = base
                .iter()
                .map(|p| [p[0] * scale, p[1] * scale, p[2] * scale])
                .collect();
            let dist = 0.3 * scale;
            let plane = SectionPlane::new(Vec3::X, dist).unwrap();
            let normal = Vec3::X.as_dvec3();
            let offset = f64::from(dist);
            let result = plane_section(&pos, &idx, plane);
            assert!(!result.polylines.is_empty(), "no contour at scale {scale}");
            for line in &result.polylines {
                for &p in &line.points {
                    // Tolerance scales with coordinate magnitude (f32 input).
                    let tol = 1.0e-6 * f64::from(scale).max(1.0);
                    assert!(
                        (normal.dot(p) - offset).abs() <= tol,
                        "off-plane {} at scale {scale}",
                        (normal.dot(p) - offset).abs()
                    );
                }
            }
        }
    }

    /// Name every variant so the match stays exhaustive.
    fn variant_name(error: SectionError) -> &'static str {
        match error {
            SectionError::NonFinite => "NonFinite",
            SectionError::NonUnitNormal => "NonUnitNormal",
            SectionError::DegenerateNormal => "DegenerateNormal",
        }
    }

    #[test]
    fn every_section_error_variant_renders_an_operator_message() {
        let variants = [
            SectionError::NonFinite,
            SectionError::NonUnitNormal,
            SectionError::DegenerateNormal,
        ];
        for variant in &variants {
            assert!(!variant_name(*variant).is_empty());
            let message = variant.to_string();
            assert!(!message.trim().is_empty(), "empty message for {variant:?}");
            assert!(
                !message.contains("occlu-") && !message.contains("occlu_"),
                "operator message names an internal crate: {message:?}"
            );
        }
    }
