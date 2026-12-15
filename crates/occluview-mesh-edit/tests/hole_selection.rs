//! Marked fill scenarios: rim hold, cap shape, loose pieces and rim teeth.

#![expect(
    clippy::expect_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "fixtures cast grid indices and coordinates and use expect for setup"
)]

use std::collections::{HashMap, HashSet};

use glam::Vec3;

use occluview_mesh_edit::{
    fill_selected_holes, EditVertex, FaceSelection, MeshEditBuffers, MeshEditOptions, MeshTopology,
};

fn close_holes_options() -> MeshEditOptions {
    MeshEditOptions {
        compact_vertices: true,
        heal_boundary_rims: true,
        ..MeshEditOptions::default()
    }
}

/// A flat `nu` by `nv` quad sheet with the quads where `open` returns true omitted,
/// and each remaining triangle's quad coordinates.
fn sheet(
    nu: usize,
    nv: usize,
    open: impl Fn(usize, usize) -> bool,
) -> (MeshEditBuffers, Vec<(usize, usize)>) {
    let vertices = (0..=nv)
        .flat_map(|j| (0..=nu).map(move |i| EditVertex::at([i as f32, j as f32, 0.0])))
        .collect();
    let at = |i: usize, j: usize| (j * (nu + 1) + i) as u32;
    let mut indices = Vec::new();
    let mut quads = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            if open(i, j) {
                continue;
            }
            indices.extend_from_slice(&[at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            indices.extend_from_slice(&[at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            quads.extend([(i, j); 2]);
        }
    }
    let mesh = MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    };
    (mesh, quads)
}

/// The same mesh with every triangle corner as its own vertex.
fn explode_to_soup(mesh: &MeshEditBuffers) -> MeshEditBuffers {
    let vertices: Vec<EditVertex> = mesh
        .indices
        .iter()
        .map(|&index| mesh.vertices[index as usize])
        .collect();
    MeshEditBuffers {
        indices: (0..vertices.len() as u32).collect(),
        vertices,
        topology: mesh.topology,
    }
}

/// Number of boundary half-edges, with bit-identical corner positions taken as one.
fn open_edges(mesh: &MeshEditBuffers) -> usize {
    let key = |index: u32| mesh.vertices[index as usize].position.map(f32::to_bits);
    let mut directed = HashSet::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        for side in 0..3 {
            directed.insert((key(triangle[side]), key(triangle[(side + 1) % 3])));
        }
    }
    directed
        .iter()
        .filter(|(from, to)| !directed.contains(&(*to, *from)))
        .count()
}

/// A long slot in a sheet, with a mark that stops at column `marked_to`.
fn slot_and_mark(marked_to: usize) -> (MeshEditBuffers, FaceSelection) {
    let (mesh, quads) = sheet(64, 24, |i, j| {
        (12..52).contains(&i) && (10..14).contains(&j)
    });
    let mark = quads
        .iter()
        .map(|&(i, j)| (4..marked_to).contains(&i) && (4..20).contains(&j))
        .collect();
    (mesh, FaceSelection::new(mark))
}

#[test]
fn a_hole_that_runs_out_of_the_mark_stays_open() {
    let (mesh, mark) = slot_and_mark(36);
    let result = fill_selected_holes(&mesh, &mark, close_holes_options()).expect("fill");
    assert_eq!(
        result.report.filled_holes, 0,
        "the slot is only partly marked"
    );
    assert_eq!(result.report.skipped_partial_rims, 1);
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert!(result.report.warnings.is_empty());
    assert_eq!(result.mesh, mesh, "nothing changes");
}

#[test]
fn a_hole_the_mark_all_but_covers_closes() {
    let (mesh, mark) = slot_and_mark(48);
    let before = open_edges(&mesh);
    let result = fill_selected_holes(&mesh, &mark, close_holes_options()).expect("fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.skipped_partial_rims, 0);
    assert_eq!(before - open_edges(&result.mesh), 2 * (40 + 4));
}

#[test]
fn faces_the_mark_does_not_reach_come_back_untouched() {
    let (welded, quads) = sheet(60, 40, |i, j| (8..12).contains(&i) && (8..12).contains(&j));
    let mut soup = explode_to_soup(&welded);
    for vertex in &mut soup.vertices {
        vertex.normal = [0.6, 0.0, 0.8];
    }
    let mark: Vec<bool> = quads
        .iter()
        .map(|&(i, j)| (5..15).contains(&i) && (5..15).contains(&j))
        .collect();
    let result = fill_selected_holes(
        &soup,
        &FaceSelection::new(mark.clone()),
        MeshEditOptions {
            compact_vertices: false,
            ..close_holes_options()
        },
    )
    .expect("fill");
    assert_eq!(result.report.filled_holes, 1);

    let far: Vec<usize> = (0..quads.len())
        .filter(|&triangle| quads[triangle].0 > 30)
        .collect();
    assert!(far.len() > 1_000);
    for triangle in far {
        let corners = triangle * 3..triangle * 3 + 3;
        assert_eq!(
            result.mesh.indices[corners.clone()],
            soup.indices[corners.clone()]
        );
        for &corner in &soup.indices[corners] {
            assert_eq!(
                result.mesh.vertices[corner as usize], soup.vertices[corner as usize],
                "a face far from the mark was rewritten"
            );
        }
    }
    assert_eq!(open_edges(&result.mesh), open_edges(&welded) - 4 * 4);
}

/// Open-ended circular tube with `sectors` columns and `rings` rows.
fn tube(sectors: usize, rings: usize, radius: f32, row_height: f32) -> MeshEditBuffers {
    let vertices = (0..=rings)
        .flat_map(|row| {
            (0..sectors).map(move |sector| {
                let angle = std::f32::consts::TAU * (sector as f32) / (sectors as f32);
                EditVertex::at([
                    radius * angle.cos(),
                    radius * angle.sin(),
                    row as f32 * row_height,
                ])
            })
        })
        .collect();
    let at = |sector: usize, row: usize| (row * sectors + sector % sectors) as u32;
    let mut indices = Vec::new();
    for row in 0..rings {
        for sector in 0..sectors {
            indices.extend_from_slice(&[
                at(sector, row),
                at(sector + 1, row),
                at(sector + 1, row + 1),
            ]);
            indices.extend_from_slice(&[
                at(sector, row),
                at(sector + 1, row + 1),
                at(sector, row + 1),
            ]);
        }
    }
    MeshEditBuffers {
        vertices,
        indices,
        topology: MeshTopology::TriangleMesh,
    }
}

#[test]
fn a_cut_tooth_is_closed_by_a_dome_that_follows_its_wall() {
    let (sectors, rings, radius, row_height) = (96, 12, 4.0_f32, 0.26_f32);
    let mesh = tube(sectors, rings, radius, row_height);
    let top = rings as f32 * row_height;
    let mark: Vec<bool> = (0..mesh.triangle_count())
        .map(|triangle| triangle / (2 * sectors) >= rings - 4)
        .collect();
    let result = fill_selected_holes(
        &mesh,
        &FaceSelection::new(mark),
        MeshEditOptions {
            compact_vertices: false,
            ..close_holes_options()
        },
    )
    .expect("fill");
    assert_eq!(result.report.filled_holes, 1, "the cut end closes");
    assert_eq!(result.report.skipped_damaged_rims, 0);

    let cap: Vec<Vec3> = result.mesh.vertices[mesh.vertices.len()..]
        .iter()
        .map(|vertex| Vec3::from_array(vertex.position))
        .collect();
    assert!(
        cap.len() > 500,
        "a cap at the wall's density: {}",
        cap.len()
    );
    let rise = cap.iter().map(|point| point.z).fold(f32::MIN, f32::max) - top;
    assert!(
        rise > 0.3 * radius,
        "the cap rose {rise:.2} mm over a {radius} mm tooth: a lid, not a dome"
    );
    for point in &cap {
        assert!(
            point.z > top - 1e-3,
            "the cap dips below the cut: {point:?}"
        );
        assert!(
            point.truncate().length() < radius * 1.02,
            "the cap bulges past the wall: {point:?}"
        );
    }

    let normal = |triangle: &[u32]| {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]]
            .map(|index| Vec3::from_array(result.mesh.vertices[index as usize].position));
        (b - a).cross(c - a).normalize()
    };
    let mut sides: HashMap<(u32, u32), Vec<Vec3>> = HashMap::new();
    for triangle in result.mesh.indices.as_chunks::<3>().0 {
        for side in 0..3 {
            let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
            sides
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push(normal(triangle));
        }
    }
    let top_row = (rings * sectors) as u32;
    for sector in 0..sectors as u32 {
        let (from, to) = (top_row + sector, top_row + (sector + 1) % sectors as u32);
        let normals = &sides[&(from.min(to), from.max(to))];
        assert_eq!(normals.len(), 2, "the seam is closed");
        let turn = normals[0]
            .dot(normals[1])
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        assert!(turn < 15.0, "a {turn:.0} degree crease at the seam");
    }
}

#[test]
fn the_teeth_of_a_cut_line_go_with_the_cap() {
    let (mut mesh, _) = sheet(30, 30, |i, j| {
        (10..20).contains(&i) && (10..20).contains(&j)
    });
    let at = |i: usize, j: usize| (j * 31 + i) as u32;
    let teeth: Vec<[u32; 3]> = (10..20)
        .step_by(2)
        .map(|j| [at(10, j), at(11, j + 1), at(10, j + 1)])
        .collect();
    let surface = mesh.triangle_count();
    for tooth in &teeth {
        mesh.indices.extend_from_slice(tooth);
    }
    let mark = FaceSelection::new(
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triangle| {
                triangle.iter().all(|&index| {
                    let [x, y, _] = mesh.vertices[index as usize].position;
                    (6.0..=24.0).contains(&x) && (6.0..=24.0).contains(&y)
                })
            })
            .collect(),
    );

    let result = fill_selected_holes(
        &mesh,
        &mark,
        MeshEditOptions {
            compact_vertices: false,
            ..close_holes_options()
        },
    )
    .expect("fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert_eq!(
        result.report.removed_triangles,
        teeth.len(),
        "the teeth, and nothing of the surface behind them"
    );
    assert_eq!(result.report.healed_rims, 0, "a tooth is not a defect");
    assert_eq!(
        result.mesh.indices[..surface * 3],
        mesh.indices[..surface * 3],
        "the surface behind the teeth stays"
    );
    assert_eq!(
        open_edges(&result.mesh),
        4 * 30,
        "only the sheet's border is open"
    );

    let mut seen = HashSet::new();
    for triangle in result.mesh.indices.as_chunks::<3>().0 {
        let mut triple = *triangle;
        triple.sort_unstable();
        assert!(seen.insert(triple), "a triangle doubled: {triple:?}");
    }
}

#[test]
fn a_hole_whose_unmarked_rim_lies_inside_the_marks_box_closes() {
    let (mesh, quads) = sheet(64, 24, |i, j| {
        (12..52).contains(&i) && (10..14).contains(&j)
    });
    let mark: Vec<bool> = quads
        .iter()
        .map(|&(i, j)| ((4..22).contains(&i) || (42..60).contains(&i)) && (4..20).contains(&j))
        .collect();
    let before = open_edges(&mesh);
    let result =
        fill_selected_holes(&mesh, &FaceSelection::new(mark), close_holes_options()).expect("fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.skipped_partial_rims, 0);
    assert_eq!(before - open_edges(&result.mesh), 2 * (40 + 4));
}

/// A square hole, the faces `extra` added to it, and a mark around it; `mark_extra`
/// also marks the added faces.
fn hole_with(extra: &[[u32; 3]], mark_extra: bool) -> (MeshEditBuffers, FaceSelection, usize) {
    let (mut mesh, _) = sheet(30, 30, |i, j| {
        (10..20).contains(&i) && (10..20).contains(&j)
    });
    let surface = mesh.triangle_count();
    for triangle in extra {
        mesh.indices.extend_from_slice(triangle);
    }
    let mark = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .map(|(index, triangle)| {
            (mark_extra || index < surface)
                && triangle.iter().all(|&vertex| {
                    let [x, y, _] = mesh.vertices[vertex as usize].position;
                    (6.0..=24.0).contains(&x) && (6.0..=24.0).contains(&y)
                })
        })
        .collect();
    (mesh, FaceSelection::new(mark), surface)
}

/// Vertex index `(i, j)` in the `30 x 30` sheet fixture.
fn sheet_vertex(i: usize, j: usize) -> u32 {
    (j * 31 + i) as u32
}

/// The two triangles of quad `(i, j)` in the `30 x 30` sheet fixture.
fn sheet_quad(i: usize, j: usize) -> [[u32; 3]; 2] {
    [
        [
            sheet_vertex(i, j),
            sheet_vertex(i + 1, j),
            sheet_vertex(i + 1, j + 1),
        ],
        [
            sheet_vertex(i, j),
            sheet_vertex(i + 1, j + 1),
            sheet_vertex(i, j + 1),
        ],
    ]
}

#[test]
fn a_rag_the_cut_left_hanging_in_the_hole_goes() {
    let rag = [sheet_quad(10, 14), sheet_quad(11, 14)].concat();
    let (mesh, mark, surface) = hole_with(&rag, false);
    let result = fill_selected_holes(
        &mesh,
        &mark,
        MeshEditOptions {
            compact_vertices: false,
            ..close_holes_options()
        },
    )
    .expect("fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.skipped_damaged_rims, 0);
    assert_eq!(result.report.healed_rims, 1, "the rag is one defect");
    assert_eq!(result.report.removed_triangles, rag.len());
    assert_eq!(
        result.mesh.indices[..surface * 3],
        mesh.indices[..surface * 3],
        "the sheet the rag hung on stays"
    );
    assert_eq!(
        open_edges(&result.mesh),
        4 * 30,
        "only the sheet's border is open"
    );
}

#[test]
fn unmarked_surface_outside_the_hole_is_not_a_rag() {
    let (sectors, rings) = (48, 10);
    let mesh = tube(sectors, rings, 4.0, 0.5);
    let mark: Vec<bool> = (0..mesh.triangle_count())
        .map(|triangle| triangle / (2 * sectors) >= rings - 3)
        .collect();
    let result =
        fill_selected_holes(&mesh, &FaceSelection::new(mark), close_holes_options()).expect("fill");
    assert_eq!(result.report.filled_holes, 1, "the marked end closes");
    assert_eq!(result.report.healed_rims, 0);
    assert_eq!(result.report.removed_triangles, 0);
    assert_eq!(
        open_edges(&result.mesh),
        sectors,
        "the other end stays open"
    );
}

#[test]
fn a_flake_floating_in_the_hole_goes_with_the_cap() {
    for marked in [true, false] {
        let flake = sheet_quad(14, 14);
        let (mesh, mark, surface) = hole_with(&flake, marked);
        let result = fill_selected_holes(
            &mesh,
            &mark,
            MeshEditOptions {
                compact_vertices: false,
                ..close_holes_options()
            },
        )
        .expect("fill");
        assert_eq!(result.report.filled_holes, 1, "the hole, not the flake");
        assert_eq!(result.report.skipped_damaged_rims, 0);
        assert_eq!(result.report.removed_triangles, flake.len());
        assert_eq!(
            result.mesh.indices[..surface * 3],
            mesh.indices[..surface * 3],
            "the sheet stays"
        );
        assert_eq!(
            open_edges(&result.mesh),
            4 * 30,
            "only the sheet's border is open"
        );
    }
}

#[test]
fn teeth_the_mark_missed_go_with_the_cap() {
    let teeth: Vec<[u32; 3]> = (10..20)
        .step_by(2)
        .map(|j| {
            [
                sheet_vertex(10, j),
                sheet_vertex(11, j + 1),
                sheet_vertex(10, j + 1),
            ]
        })
        .collect();
    let (mesh, mark, _) = hole_with(&teeth, false);
    let mark: Vec<bool> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(mark.as_slice())
        .map(|(triangle, &marked)| {
            marked
                && !triangle.iter().all(|&vertex| {
                    let [x, y, _] = mesh.vertices[vertex as usize].position;
                    (9.0..=10.0).contains(&x) && (10.0..=20.0).contains(&y)
                })
        })
        .collect();
    let result =
        fill_selected_holes(&mesh, &FaceSelection::new(mark), close_holes_options()).expect("fill");
    assert_eq!(result.report.filled_holes, 1);
    assert_eq!(result.report.removed_triangles, teeth.len());
    assert_eq!(result.report.healed_rims, 0, "a tooth is not a defect");
    assert_eq!(open_edges(&result.mesh), 4 * 30);
}

/// Largest turn in degrees between neighboring added triangles, and vertices added.
fn cap_crease(before: &MeshEditBuffers, after: &MeshEditBuffers) -> (f32, usize) {
    let had: HashSet<[u32; 3]> = before.indices.as_chunks::<3>().0.iter().copied().collect();
    let normal = |triangle: &[u32; 3]| {
        let [a, b, c] =
            triangle.map(|index| Vec3::from_array(after.vertices[index as usize].position));
        (b - a).cross(c - a).normalize_or_zero()
    };
    let mut sides: HashMap<(u32, u32), Vec<Vec3>> = HashMap::new();
    for triangle in after.indices.as_chunks::<3>().0 {
        if had.contains(triangle) {
            continue;
        }
        for side in 0..3 {
            let (from, to) = (triangle[side], triangle[(side + 1) % 3]);
            sides
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push(normal(triangle));
        }
    }
    let worst = sides
        .values()
        .filter(|normals| normals.len() == 2 && normals.iter().all(|&normal| normal != Vec3::ZERO))
        .map(|normals| {
            normals[0]
                .dot(normals[1])
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
        })
        .fold(0.0_f32, f32::max);
    (worst, after.vertices.len() - before.vertices.len())
}

#[test]
fn a_rim_past_the_limit_of_the_cover_closes_without_a_crease() {
    let (sectors, rings, radius, row_height) = (480, 24, 5.0_f32, 0.065_f32);
    let mut mesh = tube(sectors, rings, radius, row_height);
    let slit = |triangle: usize| {
        let (row, sector) = (triangle / (2 * sectors), (triangle / 2) % sectors);
        (10..14).contains(&row) && sector < 264
    };
    let kept: Vec<u32> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|&(triangle, _)| !slit(triangle))
        .flat_map(|(_, corners)| *corners)
        .collect();
    mesh.indices = kept;
    let mark: Vec<bool> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|triangle| {
            triangle.iter().all(|&index| {
                let z = mesh.vertices[index as usize].position[2];
                (0.3..=1.25).contains(&z)
            })
        })
        .collect();
    let result = fill_selected_holes(
        &mesh,
        &FaceSelection::new(mark),
        MeshEditOptions {
            compact_vertices: false,
            ..close_holes_options()
        },
    )
    .expect("fill");
    assert_eq!(result.report.filled_holes, 1, "the slit closes");
    let (crease, added) = cap_crease(&mesh, &result.mesh);
    assert!(added > 500, "a cap at the tube's density: {added} vertices");
    assert!(crease < 15.0, "a {crease:.0} degree crease in the cap");
}

#[test]
fn refused_hole_with_a_floating_piece_counts_both_open_rims() {
    let mesh = MeshEditBuffers {
        vertices: [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [1.0, 1.0, 0.0],
            [2.0, 1.0, 0.0],
            [2.0, 2.0, 0.0],
            [1.0, 2.0, 0.0],
        ]
        .map(EditVertex::at)
        .to_vec(),
        indices: vec![0, 1, 2, 3, 4, 5, 3, 5, 6],
        topology: MeshTopology::TriangleMesh,
    };
    let selection = FaceSelection::new(vec![true; 3]);
    let result = fill_selected_holes(&mesh, &selection, MeshEditOptions::default())
        .expect("a marked triangle and quad are valid");

    assert_eq!(result.report.filled_holes, 0, "neither rim can close");
    assert_eq!(
        result.report.skipped_damaged_rims, 2,
        "the refused hole and the piece's own open rim both count"
    );
    assert_eq!(
        result.report.warnings.len(),
        result.report.skipped_damaged_rims,
        "one warning per open rim"
    );
    assert_eq!(
        open_edges(&result.mesh),
        7,
        "the triangle rim and the quad rim both stay open"
    );
}
