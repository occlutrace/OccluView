//! Assembled test meshes and primitive negative controls.

use super::super::SyntheticMesh;
use super::surface::{band, palate, ArchSpec};
use glam::DVec3;
use std::collections::BTreeMap;

/// Triangulate the band and optional palate. The grid is clamped to `2..=300`
/// and `2..=60` cells per axis.
pub fn dental_arch(spec: &ArchSpec) -> SyntheticMesh {
    let [nt, nv] = spec.grid;
    let nt = nt.clamp(2, 300);
    let nv = nv.clamp(2, 60);
    let mut mesh = SyntheticMesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        region_ids: Vec::new(),
        analytic_surface_id: spec.asymmetry_seed,
        parameters: Vec::new(),
        spec: Some(spec.clone()),
    };
    for i in 0..=nt {
        let t = spec.theta_range[0]
            + (spec.theta_range[1] - spec.theta_range[0])
                * grid_fraction(i, nt, spec.remesh_offset);
        for j in 0..=nv {
            let v = -spec.gum_half_width_mm
                + 2. * spec.gum_half_width_mm * grid_fraction(j, nv, spec.remesh_offset);
            mesh.positions
                .extend(band(spec, t, v).0.to_array().map(|x| x as f32));
            mesh.parameters.push([t, v]);
        }
    }
    for i in 0..nt {
        for j in 0..nv {
            let a = (i * (nv + 1) + j) as u32;
            let b = a + (nv + 1) as u32;
            triangle(&mut mesh, [a, b, a + 1], 0, spec.winding);
            triangle(&mut mesh, [a + 1, b, b + 1], 0, spec.winding);
        }
    }
    if spec.palate_mm > 0. {
        let center = (mesh.positions.len() / 3) as u32;
        mesh.positions.extend([0., 0., -spec.palate_mm as f32]);
        mesh.parameters.push([0., 0.]);
        let mut previous = vec![center; nt + 1];
        for j in 1..=nv {
            let r = grid_fraction(j, nv, spec.remesh_offset);
            let mut current = Vec::new();
            for i in 0..=nt {
                let t = spec.theta_range[0]
                    + (spec.theta_range[1] - spec.theta_range[0])
                        * grid_fraction(i, nt, spec.remesh_offset);
                if j == nv {
                    current.push((i * (nv + 1)) as u32);
                } else {
                    current.push((mesh.positions.len() / 3) as u32);
                    mesh.positions
                        .extend(palate(spec, t, r).0.to_array().map(|x| x as f32));
                    mesh.parameters.push([t, r]);
                }
            }
            for i in 0..nt {
                triangle(
                    &mut mesh,
                    [previous[i], current[i], current[i + 1]],
                    1,
                    !spec.winding,
                );
                if j > 1 {
                    triangle(
                        &mut mesh,
                        [previous[i], current[i + 1], previous[i + 1]],
                        1,
                        !spec.winding,
                    );
                }
            }
            previous = current;
        }
    }
    mesh
}
fn triangle(mesh: &mut SyntheticMesh, mut t: [u32; 3], region: u16, invert: bool) {
    if invert {
        t.swap(1, 2);
    }
    mesh.triangles.extend(t);
    mesh.region_ids.push(region);
}

/// Closed prosthesis shell around `gum`: reversed intaglio and an outer
/// surface offset `thickness_mm` along +z.
///
/// Panics if `outer_spec` does not produce the same vertex and triangle
/// counts as `gum`. Stitching assumes matching topology and shared rims, not
/// just equal counts.
pub fn prosthesis_shell(
    gum: &SyntheticMesh,
    thickness_mm: f64,
    outer_spec: &ArchSpec,
) -> SyntheticMesh {
    let mut shell = gum.clone();
    for t in shell.triangles.as_chunks_mut::<3>().0.iter_mut() {
        t.swap(1, 2);
    }
    shell.region_ids.fill(2);
    let mut outer = dental_arch(outer_spec);
    assert_eq!(outer.positions.len(), gum.positions.len());
    assert_eq!(outer.triangles.len(), gum.triangles.len());
    for p in outer.positions.as_chunks_mut::<3>().0.iter_mut() {
        p[2] += thickness_mm as f32;
    }
    outer.region_ids.fill(3);
    let offset = (gum.positions.len() / 3) as u32;

    let mut edges = BTreeMap::new();
    for t in gum.triangles.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let e = if a < b { (a, b) } else { (b, a) };
            let entry = edges.entry(e).or_insert((0usize, (a, b)));
            entry.0 += 1;
        }
    }
    shell.append(&outer);
    for (_, (count, (a, b))) in edges {
        if count == 1 {
            triangle(&mut shell, [a, b, b + offset], 4, false);
            triangle(&mut shell, [a, b + offset, a + offset], 4, false);
        }
    }
    shell
}

/// Flat plane spanning x and y in `-20..=20`.
pub fn plane() -> SyntheticMesh {
    primitive(0)
}
/// Cylinder of radius 10 mm and height 30 mm.
pub fn cylinder() -> SyntheticMesh {
    primitive(1)
}
/// Sphere of radius 15 mm.
pub fn sphere() -> SyntheticMesh {
    primitive(2)
}
/// Grid mesh for `kind`: 0 plane, 1 cylinder, 2 sphere; any other value gives
/// a sphere.
fn primitive(kind: u8) -> SyntheticMesh {
    let mut mesh = SyntheticMesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        region_ids: Vec::new(),
        parameters: Vec::new(),
        analytic_surface_id: 100 + u64::from(kind),
        spec: None,
    };
    for i in 0..=40 {
        for j in 0..=20 {
            let u = f64::from(i) / 40.;
            let v = f64::from(j) / 20.;
            let a = std::f64::consts::TAU * u;
            let p = match kind {
                0 => DVec3::new(40. * u - 20., 40. * v - 20., 0.),
                1 => DVec3::new(10. * a.cos(), 10. * a.sin(), 30. * v - 15.),
                _ => {
                    let b = std::f64::consts::PI * v;
                    DVec3::new(
                        15. * a.cos() * b.sin(),
                        15. * a.sin() * b.sin(),
                        15. * b.cos(),
                    )
                }
            };
            mesh.positions.extend(p.to_array().map(|x| x as f32));
            mesh.parameters.push([u, v]);
        }
    }
    for i in 0..40 {
        for j in 0..20 {
            let a = (i * 21 + j) as u32;
            triangle(&mut mesh, [a, a + 21, a + 1], 0, false);
            triangle(&mut mesh, [a + 1, a + 21, a + 22], 0, false);
        }
    }
    mesh
}
/// Frozen, independently specified arches with different width, depth and cusp
/// layout; the fixtures do not depend on solver output.
pub fn negative_arch_pair(seed: u64) -> (SyntheticMesh, SyntheticMesh) {
    let a = ArchSpec {
        asymmetry_seed: seed,
        grid: [40, 10],
        ..ArchSpec::default()
    };
    let b = ArchSpec {
        a_mm: a.a_mm * 1.2,
        b_mm: a.b_mm * 1.2,
        asymmetry_seed: seed.wrapping_add(1000),
        teeth: 11,
        ..a.clone()
    };
    (dental_arch(&a), dental_arch(&b))
}

fn grid_fraction(index: usize, cells: usize, offset: f64) -> f64 {
    let u = index as f64 / cells as f64;
    u + offset * (std::f64::consts::PI * u).sin() * (1.7 * index as f64).sin() / cells as f64
}

/// Two-million-triangle plane.
pub fn dense_stress_plane() -> SyntheticMesh {
    let mut mesh = SyntheticMesh {
        positions: Vec::with_capacity(3 * 1001 * 1001),
        triangles: Vec::with_capacity(6_000_000),
        region_ids: vec![0; 2_000_000],
        parameters: Vec::with_capacity(1001 * 1001),
        analytic_surface_id: 999,
        spec: None,
    };
    for x in 0..=1000 {
        for y in 0..=1000 {
            mesh.positions
                .extend([x as f32 * 0.04, y as f32 * 0.04, 0.]);
            mesh.parameters
                .push([f64::from(x) / 1000., f64::from(y) / 1000.]);
        }
    }
    for x in 0..1000 {
        for y in 0..1000 {
            let a = (x * 1001 + y) as u32;
            mesh.triangles
                .extend([a, a + 1001, a + 1, a + 1, a + 1001, a + 1002]);
        }
    }
    mesh
}
