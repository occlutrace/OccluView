//! The cut-out region around a face selection: marked faces plus the surface a
//! cap may read, its map back into the scan, and the unmarked pieces left inside
//! a rim.

use glam::Vec3;

use super::CappedSurface;
use crate::holes_walk::DirectedEdgeOwners;
use crate::topology::canonical_position_key;
use crate::{EditVertex, FaceSelection, MeshEditBuffers};

/// Region margin past the marked faces' bounding box, in mean marked edge lengths.
/// `from_selection` adds [`EDGE_RINGS`] to it so a cap has ring support.
const MARK_REACH_MEAN_EDGES: f32 = 8.0;

/// Face rings counted inward from the region border. Ring 0 crosses the border;
/// faces at this ring or deeper are wholly inside.
const EDGE_RINGS: u8 = 3;

/// Flags for the faces of the region mesh a mark was built for: which are
/// marked and how many rings they sit from the region border. Indexed by
/// triangle position in that mesh; [`Self::retain_faces`] keeps them aligned.
pub(super) struct MarkedFaces {
    marked: Vec<bool>,
    from_edge: Vec<u8>,
}

impl MarkedFaces {
    pub(super) fn marked(&self) -> FaceSelection {
        FaceSelection::new(self.marked.clone())
    }

    /// Whether the region face at `triangle` is marked.
    pub(super) fn is_marked(&self, triangle: usize) -> bool {
        self.marked.get(triangle) == Some(&true)
    }

    /// Whether the face lies at least [`EDGE_RINGS`] rings inside the region border.
    pub(super) fn is_inside(&self, triangle: usize) -> bool {
        self.from_edge
            .get(triangle)
            .is_some_and(|&ring| ring >= EDGE_RINGS)
    }

    /// Whether the face crosses the region border.
    pub(super) fn is_at_edge(&self, triangle: usize) -> bool {
        self.from_edge.get(triangle) == Some(&0)
    }

    /// Keep the faces `keep` marks, in triangle order; faces past the slice are kept.
    /// Keeps `marked` and `from_edge` aligned with the mesh that remains.
    pub(super) fn retain_faces(&mut self, keep: &[bool]) {
        retain_flags(&mut self.marked, keep);
        retain_flags(&mut self.from_edge, keep);
    }

    /// Per vertex of `mesh`, whether it is a corner of a marked face.
    pub(super) fn marked_corners(&self, mesh: &MeshEditBuffers) -> Vec<bool> {
        corners_of(mesh, self.marked.iter().copied())
    }

    /// Per vertex of `mesh`, whether it is a corner of a face crossing the region border.
    pub(super) fn edge_corners(&self, mesh: &MeshEditBuffers) -> Vec<bool> {
        corners_of(mesh, self.from_edge.iter().map(|&ring| ring == 0))
    }
}

fn corners_of(mesh: &MeshEditBuffers, wanted: impl Iterator<Item = bool>) -> Vec<bool> {
    let mut corners = vec![false; mesh.vertices.len()];
    for (triangle, _) in mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(wanted)
        .filter(|&(_, wanted)| wanted)
    {
        for &vertex in triangle {
            if let Some(flag) = corners.get_mut(vertex as usize) {
                *flag = true;
            }
        }
    }
    corners
}

/// Keep the flags `keep` marks, in order; flags past the slice are kept.
fn retain_flags<T>(flags: &mut Vec<T>, keep: &[bool]) {
    let mut keep = keep.iter();
    flags.retain(|_| keep.next().copied().unwrap_or(true));
}

/// Position of a mesh vertex; `NaN` when the index is out of range.
pub(super) fn vertex_position_or_nan(mesh: &MeshEditBuffers, vertex: usize) -> Vec3 {
    mesh.vertices
        .get(vertex)
        .map_or(Vec3::NAN, |vertex| Vec3::from_array(vertex.position))
}

/// Bounding box of the marked faces, grown by [`MARK_REACH_MEAN_EDGES`] plus
/// [`EDGE_RINGS`] mean marked edge lengths; unbounded when that growth is not
/// positive and finite.
fn marked_box(mesh: &MeshEditBuffers, marked: &[bool]) -> (Vec3, Vec3) {
    let corners = mesh.indices.as_chunks::<3>().0;
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut edge_sum, mut edge_count) = (0.0_f64, 0.0_f64);
    for (triangle, _) in corners.iter().zip(marked).filter(|(_, &marked)| marked) {
        let points = triangle.map(|vertex| vertex_position_or_nan(mesh, vertex as usize));
        for (corner, point) in points.iter().enumerate() {
            // `f32::min`/`f32::max` ignore a NaN corner, so it does not grow the box.
            lo = lo.min(*point);
            hi = hi.max(*point);
            let length = point.distance(points[(corner + 1) % 3]);
            if length.is_finite() {
                edge_sum += f64::from(length);
                edge_count += 1.0;
            }
        }
    }
    // The mean edge length only scales the box margin, so f32 is enough here.
    #[allow(clippy::cast_possible_truncation)]
    let mean_edge = (edge_sum / edge_count.max(1.0)) as f32;
    let mut margin = mean_edge * (MARK_REACH_MEAN_EDGES + f32::from(EDGE_RINGS));
    // A zero or non-finite margin cannot guarantee ring support; an unbounded margin
    // admits every face with a finite corner.
    if !(margin.is_finite() && margin > 0.0) {
        margin = f32::INFINITY;
    }
    (lo - margin, hi + margin)
}

/// A mesh cut out around a selection: the marked faces and the surface within a
/// cap's reach, kept with the map back into the source mesh.
pub(super) struct MarkedRegion {
    pub(super) mesh: MeshEditBuffers,
    scan_triangles: Vec<usize>,
    scan_vertices: Vec<u32>,
    at_edge: Vec<bool>,
}

impl MarkedRegion {
    /// Cut out the region a selection can cap: every marked face and every face with a
    /// corner inside the marked faces' bounding box grown by [`MARK_REACH_MEAN_EDGES`]
    /// plus [`EDGE_RINGS`] mean marked edge lengths. The selection has one entry per
    /// source triangle; region vertices keep their source order.
    pub(super) fn from_selection(
        mesh: &MeshEditBuffers,
        selection: &FaceSelection,
    ) -> (Self, MarkedFaces) {
        let corners = mesh.indices.as_chunks::<3>().0;
        let marked = selection.as_slice();
        let (box_lo, box_hi) = marked_box(mesh, marked);
        let inside = |point: Vec3| point.cmpge(box_lo).all() && point.cmple(box_hi).all();

        let (mut triangles, mut region_marked, mut at_edge) = (Vec::new(), Vec::new(), Vec::new());
        for (index, triangle) in corners.iter().enumerate() {
            let is_marked = marked.get(index).copied().unwrap_or(false);
            let within =
                triangle.map(|vertex| inside(vertex_position_or_nan(mesh, vertex as usize)));
            if is_marked || within.contains(&true) {
                triangles.push(index);
                region_marked.push(is_marked);
                at_edge.push(within.contains(&false));
            }
        }
        let from_edge = rings_from_edge(mesh, &triangles, &at_edge);

        let mut in_region = vec![false; mesh.vertices.len()];
        for &index in &triangles {
            for &vertex in &corners[index] {
                if let Some(flag) = in_region.get_mut(vertex as usize) {
                    *flag = true;
                }
            }
        }
        let mut local_of = vec![u32::MAX; mesh.vertices.len()];
        let mut vertices: Vec<u32> = Vec::new();
        let mut region_vertices: Vec<EditVertex> = Vec::new();
        for (vertex, _) in in_region.iter().enumerate().filter(|(_, &used)| used) {
            local_of[vertex] = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
            vertices.push(u32::try_from(vertex).unwrap_or(u32::MAX));
            region_vertices.push(mesh.vertices[vertex]);
        }
        let indices = triangles
            .iter()
            .flat_map(|&index| corners[index])
            .map(|vertex| local_of.get(vertex as usize).copied().unwrap_or(u32::MAX))
            .collect();

        let region = Self {
            mesh: MeshEditBuffers {
                vertices: region_vertices,
                indices,
                topology: mesh.topology,
            },
            scan_triangles: triangles,
            scan_vertices: vertices,
            at_edge,
        };
        let faces = MarkedFaces {
            marked: region_marked,
            from_edge,
        };
        (region, faces)
    }

    /// Put a capped region back into the scan; scan triangle order is kept and caps follow.
    pub(super) fn splice(&self, mesh: &MeshEditBuffers, capped: CappedSurface) -> CappedSurface {
        let scan_vertices = mesh.vertices.len();
        let region_vertices = self.scan_vertices.len();
        let mut vertices = mesh.vertices.clone();
        vertices.extend(capped.vertices.iter().skip(region_vertices));
        let mut scan_index = |local: u32| -> u32 {
            let local = local as usize;
            match self.scan_vertices.get(local) {
                Some(&vertex) => {
                    vertices[vertex as usize].normal = capped.vertices[local].normal;
                    vertex
                }
                // Filler vertices follow the region's, in the order the cap appended them.
                None => {
                    u32::try_from(scan_vertices + (local - region_vertices)).unwrap_or(u32::MAX)
                }
            }
        };

        let scan_triangles = mesh.triangle_count();
        let mut kept = capped.kept.as_ref().map(|_| vec![true; scan_triangles]);
        let mut indices: Vec<u32> = Vec::with_capacity(mesh.indices.len() + capped.indices.len());
        let mut rewritten = capped.indices.as_chunks::<3>().0.iter();
        let mut region = self.scan_triangles.iter().copied().enumerate().peekable();
        for (index, triangle) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let Some((slot, _)) = region.next_if(|&(_, scan)| scan == index) else {
                indices.extend_from_slice(triangle);
                continue;
            };
            let survived = capped.kept.as_ref().is_none_or(|kept| kept[slot]);
            if let Some(kept) = kept.as_mut() {
                kept[index] = survived;
            }
            if !survived {
                continue;
            }
            // A border face keeps its scan triangle; boundary splitting can duplicate
            // one of its corners into a vertex the scan does not have.
            match rewritten.next() {
                Some(_) if self.at_edge[slot] => indices.extend_from_slice(triangle),
                Some(triangle) => indices.extend(triangle.iter().map(|&local| scan_index(local))),
                None => {}
            }
        }
        indices.extend(rewritten.flatten().map(|&local| scan_index(local)));

        CappedSurface {
            vertices,
            indices,
            kept,
        }
    }
}

/// Rings from the region's edge, crossed once per shared position and capped at [`EDGE_RINGS`].
fn rings_from_edge(mesh: &MeshEditBuffers, triangles: &[usize], at_edge: &[bool]) -> Vec<u8> {
    let mut rings: Vec<u8> = at_edge
        .iter()
        .map(|&at_edge| if at_edge { 0 } else { EDGE_RINGS })
        .collect();
    let mut frontier: Vec<usize> = (0..triangles.len())
        .filter(|&slot| rings[slot] == 0)
        .collect();
    if frontier.is_empty() {
        return rings;
    }

    let corners = mesh.indices.as_chunks::<3>().0;
    // Corners sorted by position, so equal positions form a run.
    let mut by_position: Vec<([u32; 3], usize)> = triangles
        .iter()
        .enumerate()
        .flat_map(|(slot, &index)| {
            corners[index]
                .iter()
                .enumerate()
                .map(move |(corner, &vertex)| {
                    let key = mesh
                        .vertices
                        .get(vertex as usize)
                        .map_or([u32::MAX; 3], |vertex| {
                            canonical_position_key(vertex.position)
                        });
                    (key, slot * 3 + corner)
                })
        })
        .collect();
    by_position.sort_unstable();
    let mut run_of = vec![0_usize; by_position.len()];
    let mut run_starts: Vec<usize> = Vec::new();
    for (index, (key, corner)) in by_position.iter().enumerate() {
        if index == 0 || by_position[index - 1].0 != *key {
            run_starts.push(index);
        }
        run_of[*corner] = run_starts.len() - 1;
    }
    run_starts.push(by_position.len());

    // A position hands out its faces once, to whoever reaches it first.
    let mut spent = vec![false; run_starts.len()];
    for depth in 1..EDGE_RINGS {
        let mut grown: Vec<usize> = Vec::new();
        for &slot in &frontier {
            for &run in &run_of[slot * 3..slot * 3 + 3] {
                if std::mem::replace(&mut spent[run], true) {
                    continue;
                }
                for &(_, neighbour) in &by_position[run_starts[run]..run_starts[run + 1]] {
                    let neighbour = neighbour / 3;
                    if rings[neighbour] > depth {
                        rings[neighbour] = depth;
                        grown.push(neighbour);
                    }
                }
            }
        }
        frontier = grown;
    }
    rings
}

#[derive(Default)]
pub(super) struct HoleLeftovers {
    /// Triangles of all pieces, sorted ascending.
    pub(super) faces: Vec<usize>,
    /// Number of distinct pieces.
    pub(super) piece_count: usize,
}

/// Unmarked pieces hanging inside one of `holes`, inclusive `(lo, hi)` boxes; `mesh` must
/// be welded and `owner_by_edge` is its directed-edge owner map. A piece is a leftover
/// when it joins a marked face over at least one edge, stays off the region border, has
/// at least as many open edges as joins, and lies inside one hole's box.
pub(super) fn hole_leftovers(
    mesh: &MeshEditBuffers,
    mark: &MarkedFaces,
    holes: &[(Vec3, Vec3)],
    owner_by_edge: &DirectedEdgeOwners,
) -> HoleLeftovers {
    let mut leftovers = HoleLeftovers::default();
    if holes.is_empty() {
        return leftovers;
    }
    let triangles = mesh.indices.as_chunks::<3>().0;
    let mut seen = vec![false; triangles.len()];
    for start in 0..triangles.len() {
        if seen[start] || mark.is_marked(start) {
            continue;
        }
        seen[start] = true;
        let mut piece = vec![start];
        // The piece's outline: open edges and edges with a marked face across.
        let (mut open, mut joined, mut goes_on) = (0_usize, 0_usize, false);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut next = 0;
        while let Some(&face) = piece.get(next) {
            next += 1;
            goes_on |= mark.is_at_edge(face);
            let triangle = triangles[face];
            for side in 0..3 {
                let corner = Vec3::from_array(mesh.vertices[triangle[side] as usize].position);
                (lo, hi) = (lo.min(corner), hi.max(corner));
                match owner_by_edge
                    .owner(triangle[(side + 1) % 3] as usize, triangle[side] as usize)
                {
                    None => open += 1,
                    Some(across) if mark.is_marked(across) => joined += 1,
                    Some(across) => {
                        if !std::mem::replace(&mut seen[across], true) {
                            piece.push(across);
                        }
                    }
                }
            }
        }
        let in_a_hole = holes
            .iter()
            .any(|&(hole_lo, hole_hi)| lo.cmpge(hole_lo).all() && hi.cmple(hole_hi).all());
        if !goes_on && joined > 0 && open >= joined && in_a_hole {
            leftovers.faces.extend(piece);
            leftovers.piece_count += 1;
        }
    }
    leftovers.faces.sort_unstable();
    leftovers
}
