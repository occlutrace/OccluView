use crate::holes_region::MarkedFaces;
use crate::holes_walk::DirectedEdgeOwners;
use crate::MeshEditBuffers;
use glam::Vec3;

/// `mesh` without the `gone` faces (ascending), and `mark` brought in line
/// with it.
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

/// The box of a rim's vertices.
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

/// One rim about to be capped, with what goes with its cap taken off.
pub(super) struct TrimmedRim {
    /// The rim's vertices in ring order, tooth tips left out.
    pub(super) vertices: Vec<usize>,
    /// The rim's teeth, and the loose pieces in its hole, as triangles of the
    /// mesh they were taken from.
    pub(super) removed_faces: Vec<usize>,
}

/// The rims about to be capped with their teeth off, and the mesh without
/// those teeth and without the loose pieces in the rims' holes.
pub(super) struct TrimmedRims {
    pub(super) mesh: MeshEditBuffers,
    pub(super) rims: Vec<TrimmedRim>,
}

/// Take the teeth off the rims about to be capped and the loose pieces out of
/// their holes. A tooth owns two rim edges in a row, so it hangs on the surface
/// by its third edge and sticks into the hole. One round only: the faces behind
/// the teeth are surface. Teeth of a held rim go whether marked or not. With
/// `mark`, a rim on a loose piece inside another rim's hole is not capped. See
/// [`debris_by_rim`].
pub(super) fn trim_rim_teeth(
    mesh: &MeshEditBuffers,
    rims: &[&[usize]],
    owner_by_edge: &DirectedEdgeOwners,
    mark: Option<&MarkedFaces>,
) -> TrimmedRims {
    let debris = mark.map(|mark| debris_by_rim(mesh, rims, mark));
    let mut rims: Vec<TrimmedRim> = rims
        .iter()
        .enumerate()
        .filter(|&(slot, _)| debris.as_ref().is_none_or(|debris| debris[slot].is_some()))
        .map(|(slot, rim)| {
            let rim_len = rim.len();
            let owner = |index: usize| owner_by_edge.owner(rim[index], rim[(index + 1) % rim_len]);
            // The vertex after edge `index` is a tooth's tip when one face
            // owns that edge and the next, and the face has surface behind it.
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
            // A rim needs three vertices left. When one face owns the whole
            // rim every vertex reads as a tip and the rim is left as it is.
            if rim_len - tips < 3 {
                return TrimmedRim {
                    vertices: rim.to_vec(),
                    removed_faces: pieces,
                };
            }
            pieces.extend(tip_of.iter().flatten());
            TrimmedRim {
                // The tips go; the test above required a surface edge behind
                // each tooth.
                vertices: (0..rim_len)
                    .filter(|&index| tip_of[(index + rim_len - 1) % rim_len].is_none())
                    .map(|index| rim[index])
                    .collect(),
                removed_faces: pieces,
            }
        })
        .collect();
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
    TrimmedRims {
        mesh: MeshEditBuffers {
            vertices: mesh.vertices.clone(),
            indices,
            topology: mesh.topology,
        },
        rims,
    }
}

/// For each rim about to be capped, the faces of the loose pieces in its hole,
/// or `None` for a rim that is itself on such a piece. A piece is loose when
/// none of its faces reaches the region's edge. A loose piece inside another
/// rim's box floats in that rim's hole: it goes with the cap of that hole and
/// stays if the hole stays open.
fn debris_by_rim(
    mesh: &MeshEditBuffers,
    rims: &[&[usize]],
    mark: &MarkedFaces,
) -> Vec<Option<Vec<usize>>> {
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
    // Per piece, its box, and whether it is loose: it has faces, and the scan
    // does not go on past any of them.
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

    // The rim whose hole each loose piece lies in: the first that has it.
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
    debris
}

/// Record that `dropped` (ascending) of the surviving triangles are gone:
/// `kept` is over the `original` triangles the run started with.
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
