//! Rim trimming: remove rim-tip faces and the unmarked pieces a hole contains, then drop their triangles.

use crate::holes_region::MarkedFaces;
use crate::holes_walk::DirectedEdgeOwners;
use crate::MeshEditBuffers;
use glam::Vec3;

/// `mesh` without the `gone` faces (ascending); `mark` follows.
pub(super) fn mesh_without_faces(
    mesh: &MeshEditBuffers,
    mark: &mut MarkedFaces,
    gone: &[usize],
) -> MeshEditBuffers {
    let mut gone = gone.iter().copied().peekable();
    let keep: Vec<bool> = (0..mesh.triangle_count())
        .map(|face| gone.next_if_eq(&face).is_none())
        .collect();
    mark.retain_faces(&keep);
    MeshEditBuffers {
        vertices: mesh.vertices.clone(),
        indices: mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&keep)
            .filter(|&(_, &keep)| keep)
            .flat_map(|(triangle, _)| *triangle)
            .collect(),
        topology: mesh.topology,
    }
}

/// Axis-aligned box of the rim's positions; an out-of-range vertex adds no point.
pub(super) fn rim_box(mesh: &MeshEditBuffers, rim: &[usize]) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &vertex in rim {
        let point = mesh
            .vertices
            .get(vertex)
            .map_or(Vec3::NAN, |vertex| Vec3::from_array(vertex.position));
        (lo, hi) = (lo.min(point), hi.max(point));
    }
    (lo, hi)
}

/// One rim about to be capped, with its teeth and debris removed.
pub(super) struct TrimmedRim {
    /// Rim vertices after tip removal.
    pub(super) vertices: Vec<usize>,
    /// Face indices in the mesh passed to [`trim_rim_teeth`], removed with this rim.
    pub(super) removed_faces: Vec<usize>,
}

/// The rims about to be capped, and the mesh with their teeth and debris gone.
pub(super) struct TrimmedRims {
    /// The mesh passed to [`trim_rim_teeth`] with every removed face dropped.
    pub(super) mesh: MeshEditBuffers,
    /// One entry per rim that is still capped.
    pub(super) rims: Vec<TrimmedRim>,
    /// For each rim left out for lying on a loose piece, its place among `rims`
    /// when the hole holding that piece is being capped.
    pub(super) dropped: Vec<Option<usize>>,
}

/// Take teeth off the rims and loose pieces out of their holes in one round.
/// A rim on a loose piece inside another rim's hole is not capped.
pub(super) fn trim_rim_teeth(
    mesh: &MeshEditBuffers,
    rims: &[&[usize]],
    owner_by_edge: &DirectedEdgeOwners,
    mark: Option<&MarkedFaces>,
) -> TrimmedRims {
    let (debris, parent_of) = match mark {
        Some(mark) => {
            let (debris, parent_of) = debris_by_rim(mesh, rims, mark);
            (Some(debris), parent_of)
        }
        None => (None, vec![None; rims.len()]),
    };
    let mut surviving: Vec<usize> = Vec::with_capacity(rims.len());
    let mut dropped_parents: Vec<Option<usize>> = Vec::new();
    let mut trimmed: Vec<TrimmedRim> = Vec::with_capacity(rims.len());
    for (slot, rim) in rims.iter().enumerate() {
        if debris.as_ref().is_some_and(|debris| debris[slot].is_none()) {
            dropped_parents.push(parent_of[slot]);
            continue;
        }
        surviving.push(slot);
        let rim_len = rim.len();
        let owner = |index: usize| owner_by_edge.owner(rim[index], rim[(index + 1) % rim_len]);
        // A tip is one face owning two rim edges in a row, with surface behind it.
        let tip_of: Vec<Option<usize>> = (0..rim_len)
            .map(|index| {
                let face =
                    owner(index).filter(|&face| owner((index + 1) % rim_len) == Some(face))?;
                let (root_from, root_to) = (rim[index], rim[(index + 2) % rim_len]);
                owner_by_edge
                    .owner(root_from, root_to)
                    .is_some()
                    .then_some(face)
            })
            .collect();
        let tips = tip_of.iter().flatten().count();
        let mut pieces = debris
            .as_ref()
            .and_then(|debris| debris[slot].clone())
            .unwrap_or_default();
        // A rim needs three vertices left; if one face owns the whole rim, leave it.
        if rim_len - tips < 3 {
            trimmed.push(TrimmedRim {
                vertices: rim.to_vec(),
                removed_faces: pieces,
            });
            continue;
        }
        pieces.extend(tip_of.iter().flatten());
        trimmed.push(TrimmedRim {
            vertices: (0..rim_len)
                .filter(|&index| tip_of[(index + rim_len - 1) % rim_len].is_none())
                .map(|index| rim[index])
                .collect(),
            removed_faces: pieces,
        });
    }
    let mut rims = trimmed;
    let mut teeth: Vec<usize> = rims
        .iter()
        .flat_map(|rim| rim.removed_faces.iter().copied())
        .collect();
    teeth.sort_unstable();
    teeth.dedup();
    for rim in &mut rims {
        rim.removed_faces.sort_unstable();
    }

    let mut next_tooth = teeth.into_iter().peekable();
    let indices = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|&(index, _)| next_tooth.next_if_eq(&index).is_none())
        .flat_map(|(_, triangle)| *triangle)
        .collect();
    let dropped = dropped_parents
        .into_iter()
        .map(|parent| parent.and_then(|parent| surviving.binary_search(&parent).ok()))
        .collect();
    TrimmedRims {
        mesh: MeshEditBuffers {
            vertices: mesh.vertices.clone(),
            indices,
            topology: mesh.topology,
        },
        rims,
        dropped,
    }
}

/// For each rim, the faces of loose pieces in its hole; `None` when the rim is on
/// one. Also gives the hole holding the piece each such rim lies on.
fn debris_by_rim(
    mesh: &MeshEditBuffers,
    rims: &[&[usize]],
    mark: &MarkedFaces,
) -> (Vec<Option<Vec<usize>>>, Vec<Option<usize>>) {
    let triangles = mesh.indices.as_chunks::<3>().0;
    // The piece of every vertex: the lowest vertex it is joined to.
    let mut piece_of: Vec<usize> = (0..mesh.vertices.len()).collect();
    let root = |piece_of: &mut [usize], mut vertex: usize| {
        while piece_of[vertex] != vertex {
            piece_of[vertex] = piece_of[piece_of[vertex]];
            vertex = piece_of[vertex];
        }
        vertex
    };
    for triangle in triangles {
        let [a, b, c] = triangle.map(|vertex| root(&mut piece_of, vertex as usize));
        let lowest = a.min(b).min(c);
        for joined in [a, b, c] {
            piece_of[joined] = lowest;
        }
    }
    let mut boxes = vec![(Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)); mesh.vertices.len()];
    let mut loose = vec![false; mesh.vertices.len()];
    let mut goes_on = vec![false; mesh.vertices.len()];
    for (face, triangle) in triangles.iter().enumerate() {
        let piece = root(&mut piece_of, triangle[0] as usize);
        goes_on[piece] |= mark.is_at_edge(face);
        loose[piece] = !goes_on[piece];
        for &vertex in triangle {
            let point = mesh
                .vertices
                .get(vertex as usize)
                .map_or(Vec3::NAN, |vertex| Vec3::from_array(vertex.position));
            boxes[piece] = (boxes[piece].0.min(point), boxes[piece].1.max(point));
        }
    }

    let mut hole_of: Vec<Option<usize>> = vec![None; mesh.vertices.len()];
    for (slot, rim) in rims.iter().enumerate() {
        let Some(&first) = rim.first() else {
            continue;
        };
        let own = root(&mut piece_of, first);
        let (lo, hi) = rim_box(mesh, rim);
        for piece in 0..mesh.vertices.len() {
            let (piece_lo, piece_hi) = boxes[piece];
            if piece != own
                && loose[piece]
                && hole_of[piece].is_none()
                && piece_lo.cmpge(lo).all()
                && piece_hi.cmple(hi).all()
            {
                hole_of[piece] = Some(slot);
            }
        }
    }

    let parent_of: Vec<Option<usize>> = rims
        .iter()
        .map(|rim| {
            rim.first()
                .and_then(|&first| hole_of[root(&mut piece_of, first)])
        })
        .collect();
    let mut debris: Vec<Option<Vec<usize>>> = rims
        .iter()
        .map(|rim| {
            let on_debris = rim
                .first()
                .is_some_and(|&first| hole_of[root(&mut piece_of, first)].is_some());
            (!on_debris).then(Vec::new)
        })
        .collect();
    for (face, triangle) in triangles.iter().enumerate() {
        let piece = root(&mut piece_of, triangle[0] as usize);
        if let Some(faces) = hole_of[piece].and_then(|slot| debris[slot].as_mut()) {
            faces.push(face);
        }
    }
    (debris, parent_of)
}

/// Mark the `dropped` positions, ascending among the currently kept triangles, as gone.
pub(super) fn drop_triangles(kept: &mut Option<Vec<bool>>, original: usize, dropped: &[usize]) {
    if dropped.is_empty() {
        return;
    }
    let kept = kept.get_or_insert_with(|| vec![true; original]);
    let mut dropped = dropped.iter().copied().peekable();
    for (survivor, flag) in kept.iter_mut().filter(|flag| **flag).enumerate() {
        if dropped.next_if_eq(&survivor).is_some() {
            *flag = false;
        }
    }
}
