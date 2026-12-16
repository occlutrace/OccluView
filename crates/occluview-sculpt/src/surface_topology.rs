//! Welded surface topology: groups, adjacency and overlay rows.
//! Base rows are frozen after construction; edits replace them through overlays.

use crate::hash::FxHashMap;

/// Invalid caller-owned mesh buffers refused before constructing a surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SculptInputError {
    /// Position buffer length is not a multiple of three.
    IncompletePositions,
    /// Index buffer length is not a multiple of three.
    IncompleteTriangles,
    /// A position coordinate is NaN or infinite.
    NonFinitePositions,
    /// A triangle corner addresses a vertex past the position count.
    InvalidTriangleIndex,
    /// Vertex or index counts do not fit in `u32`.
    IndexCapacityExceeded,
}

impl std::fmt::Display for SculptInputError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::IncompletePositions => "sculpt positions must contain complete xyz triples",
            Self::IncompleteTriangles => "sculpt indices must contain complete triangles",
            Self::NonFinitePositions => "sculpt positions must be finite",
            Self::InvalidTriangleIndex => "sculpt triangle addresses an unavailable vertex",
            Self::IndexCapacityExceeded => "sculpt mesh exceeds the supported index capacity",
        })
    }
}

impl std::error::Error for SculptInputError {}

pub(crate) fn position_key(point: [f32; 3]) -> (u32, u32, u32) {
    let bits = point.map(|coordinate| {
        if coordinate == 0.0 {
            0
        } else {
            coordinate.to_bits()
        }
    });
    (bits[0], bits[1], bits[2])
}

/// A welded group and its distance from a dab center.
#[derive(Clone, Copy, Debug)]
pub struct SurfacePoint {
    /// Welded group shared by duplicate corners.
    pub group: u32,
    /// Millimeters from the dab center.
    pub distance: f64,
}

/// Welded groups over duplicate STL corners, leaving the caller's buffers intact.
#[derive(Default)]
pub struct SurfaceTopology {
    vertex_group: Vec<u32>,
    member_off: Vec<u32>,
    members: Vec<u32>,
    adj_off: Vec<u32>,
    adj: Vec<u32>,
    triangles: Vec<[u32; 3]>,
    triangle_off: Vec<u32>,
    incident_triangles: Vec<u32>,
    base_groups: u32,
    base_triangles: u32,
    added_members: Vec<u32>,
    // Hot adjacency rows, read once a stroke edits topology: fixed short-key hash.
    neighbor_overlay: FxHashMap<u32, Vec<u32>>,
    incident_overlay: FxHashMap<u32, Vec<u32>>,
}

/// The faces on one edge, truncated at `CAPACITY` for a long non-manifold fan.
#[derive(Clone, Copy, Debug)]
pub struct EdgeFaces {
    len: usize,
    faces: [u32; EdgeFaces::CAPACITY],
}

impl EdgeFaces {
    const CAPACITY: usize = 8;
}

impl std::ops::Deref for EdgeFaces {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        &self.faces[..self.len]
    }
}

impl SurfaceTopology {
    /// Weld `tris` over `verts` into groups and build adjacency.
    ///
    /// # Errors
    /// Refuses malformed buffers, non-finite positions, bad corners or counts past u32.
    pub fn new(verts: &[f32], tris: &[u32]) -> Result<SurfaceTopology, SculptInputError> {
        let vertex_count = validate_buffers(verts, tris)?;
        let (vertex_group, group_count) = weld_groups(verts, vertex_count);
        let (member_off, members) = build_member_rows(&vertex_group, vertex_count, group_count);
        let triangles = weld_triangles(tris, &vertex_group);
        let (adj_off, adj) = build_adjacency(&triangles, group_count);
        let (triangle_off, incident_triangles) = build_incident(&triangles, group_count);
        let base_triangles = triangles.len() as u32;
        Ok(SurfaceTopology {
            vertex_group,
            member_off,
            members,
            adj_off,
            adj,
            triangles,
            triangle_off,
            incident_triangles,
            base_groups: group_count,
            base_triangles,
            added_members: Vec::new(),
            neighbor_overlay: FxHashMap::default(),
            incident_overlay: FxHashMap::default(),
        })
    }

    /// Number of welded groups, including appended densification groups.
    pub fn group_count(&self) -> usize {
        self.base_groups as usize + self.added_members.len()
    }

    /// Groups present at construction; appended densification groups start here.
    pub fn base_group_count(&self) -> u32 {
        self.base_groups
    }

    /// Number of live faces.
    pub fn triangle_len(&self) -> u32 {
        self.triangles.len() as u32
    }

    /// Truncate the live face prefix; group rows are journaled separately.
    pub fn truncate_triangles(&mut self, len: u32) {
        self.triangles.truncate(len as usize);
    }

    #[inline]
    /// Welded group holding `vertex`.
    pub fn group_of(&self, vertex: u32) -> u32 {
        self.vertex_group[vertex as usize]
    }

    #[inline]
    /// Vertex ids welded into `group`, in ascending order.
    pub fn members(&self, group: u32) -> &[u32] {
        if group < self.base_groups {
            let start = self.member_off[group as usize] as usize;
            let end = self.member_off[group as usize + 1] as usize;
            &self.members[start..end]
        } else {
            let slot = (group - self.base_groups) as usize;
            &self.added_members[slot..=slot]
        }
    }

    #[inline]
    /// The lowest vertex id in a group, used as its position carrier.
    pub fn representative(&self, group: u32) -> u32 {
        if group < self.base_groups {
            self.members[self.member_off[group as usize] as usize]
        } else {
            self.added_members[(group - self.base_groups) as usize]
        }
    }

    #[inline]
    fn base_neighbors(&self, group: u32) -> &[u32] {
        let start = self.adj_off[group as usize] as usize;
        let end = self.adj_off[group as usize + 1] as usize;
        &self.adj[start..end]
    }

    #[inline]
    fn base_incident(&self, group: u32) -> &[u32] {
        let start = self.triangle_off[group as usize] as usize;
        let end = self.triangle_off[group as usize + 1] as usize;
        &self.incident_triangles[start..end]
    }

    #[inline]
    /// One-ring group neighbors, following any densification overlay.
    pub fn neighbors(&self, group: u32) -> &[u32] {
        // Overlays stay empty until a session densifies; skip the hash lookup.
        if self.neighbor_overlay.is_empty() && group < self.base_groups {
            return self.base_neighbors(group);
        }
        self.neighbors_or_empty(group)
    }

    #[inline]
    /// Faces touching `group`, following overlay rewrites.
    pub fn incident_triangles(&self, group: u32) -> &[u32] {
        if self.incident_overlay.is_empty() && group < self.base_groups {
            return self.base_incident(group);
        }
        if let Some(row) = self.incident_overlay.get(&group) {
            return row;
        }
        if group < self.base_groups {
            self.base_incident(group)
        } else {
            &[]
        }
    }

    /// Incident row, empty for a group with no row.
    pub fn incident_or_empty(&self, group: u32) -> Vec<u32> {
        if let Some(row) = self.incident_overlay.get(&group) {
            return row.clone();
        }
        if group < self.base_groups {
            return self.base_incident(group).to_vec();
        }
        Vec::new()
    }

    /// Incident faces for `group`, without the base-row fast path of [`Self::incident_triangles`].
    pub fn incident_triangles_or_empty(&self, group: u32) -> &[u32] {
        if let Some(row) = self.incident_overlay.get(&group) {
            return row;
        }
        if group < self.base_groups {
            return self.base_incident(group);
        }
        &[]
    }

    /// One-ring neighbors of `group`, without the base-row fast path of [`Self::neighbors`].
    pub fn neighbors_or_empty(&self, group: u32) -> &[u32] {
        if let Some(row) = self.neighbor_overlay.get(&group) {
            return row;
        }
        if group < self.base_groups {
            return self.base_neighbors(group);
        }
        &[]
    }

    /// The faces carrying the edge between `a` and `b`, read off `a`'s incident row.
    pub fn edge_triangles(&self, a: u32, b: u32) -> EdgeFaces {
        let mut edge = EdgeFaces {
            len: 0,
            faces: [0; EdgeFaces::CAPACITY],
        };
        if a == b {
            return edge;
        }
        for &triangle in self.incident_triangles(a) {
            if edge.len == EdgeFaces::CAPACITY {
                break;
            }
            if edge.faces[..edge.len].contains(&triangle) {
                continue;
            }
            if self
                .triangles
                .get(triangle as usize)
                .is_some_and(|corners| corners.contains(&b))
            {
                edge.faces[edge.len] = triangle;
                edge.len += 1;
            }
        }
        edge
    }

    #[inline]
    /// Face corners, or `None` past the live prefix.
    pub fn triangle(&self, triangle: u32) -> Option<[u32; 3]> {
        self.triangles.get(triangle as usize).copied()
    }

    /// Reserve capacity for `groups` more groups, `triangles` more faces and `rows` overlay rows.
    pub fn reserve_growth(&mut self, groups: usize, triangles: usize, rows: usize) {
        self.vertex_group.reserve(groups);
        self.added_members.reserve(groups);
        self.triangles.reserve(triangles);
        self.neighbor_overlay.reserve(rows);
        self.incident_overlay.reserve(rows);
    }

    /// Append a group carried by `vertex` and return its id.
    pub fn append_group(&mut self, vertex: u32) -> u32 {
        let group = self.base_groups + self.added_members.len() as u32;
        self.vertex_group.push(group);
        self.added_members.push(vertex);
        group
    }

    /// Replace a neighbor row wholesale; it is sorted and deduped.
    pub fn set_neighbors(&mut self, group: u32, mut row: Vec<u32>) {
        row.sort_unstable();
        row.dedup();
        self.neighbor_overlay.insert(group, row);
    }

    /// Replace an incident-triangle row wholesale; it is sorted and deduped.
    pub fn set_incident(&mut self, group: u32, mut row: Vec<u32>) {
        row.sort_unstable();
        row.dedup();
        self.incident_overlay.insert(group, row);
    }

    /// Rewrite one triangle's group triple in place; new faces use
    /// [`Self::append_triangle`]. The face count must stay in step with the journal.
    pub fn rewrite_triangle(&mut self, triangle: u32, corners: [u32; 3]) {
        let slot = triangle as usize;
        if self.triangles.len() <= slot {
            self.triangles.resize(slot + 1, [0; 3]);
        }
        self.triangles[slot] = corners;
    }

    /// Append a face and return its id.
    pub fn append_triangle(&mut self, corners: [u32; 3]) -> u32 {
        let id = self.triangles.len() as u32;
        self.triangles.push(corners);
        id
    }

    /// Drop appended groups, the triangle tail, and overlay rows keyed by dropped groups.
    /// Rows of retained groups that reference dropped groups are left for the caller to rebuild;
    /// the caller also truncates its own buffers to the same ids.
    pub fn truncate_appended(&mut self, base_groups: u32, base_triangles: u32) {
        let base = self.base_groups;
        let base_groups = base_groups.max(base);
        let base_triangle_count = self.base_triangles;
        self.added_members
            .truncate(base_groups.saturating_sub(base) as usize);
        self.vertex_group.retain(|&group| group < base_groups);
        self.neighbor_overlay
            .retain(|&group, _| group < base_groups);
        self.incident_overlay
            .retain(|&group, _| group < base_groups);
        self.triangles
            .truncate(base_triangles.max(base_triangle_count) as usize);
    }

    /// Test helper: expand `vertices` over exactly `rings` connected one-rings into welded groups.
    #[cfg(test)]
    fn vertex_ring_groups(&self, vertices: &[u32], rings: u32) -> Option<Vec<u32>> {
        let mut selected = vec![false; self.group_count()];
        let mut frontier = Vec::new();
        for &vertex in vertices {
            let &group = self.vertex_group.get(vertex as usize)?;
            if !selected[group as usize] {
                selected[group as usize] = true;
                frontier.push(group);
            }
        }
        for _ in 0..rings {
            let mut next = Vec::new();
            for &group in &frontier {
                for &neighbor in self.neighbors(group) {
                    if !selected[neighbor as usize] {
                        selected[neighbor as usize] = true;
                        next.push(neighbor);
                    }
                }
            }
            frontier = next;
            if frontier.is_empty() {
                break;
            }
        }
        Some(
            selected
                .into_iter()
                .enumerate()
                .filter_map(|(group, included)| included.then_some(group as u32))
                .collect(),
        )
    }
}

fn validate_buffers(verts: &[f32], tris: &[u32]) -> Result<usize, SculptInputError> {
    if !verts.len().is_multiple_of(3) {
        return Err(SculptInputError::IncompletePositions);
    }
    if !tris.len().is_multiple_of(3) {
        return Err(SculptInputError::IncompleteTriangles);
    }
    if verts.iter().any(|coordinate| !coordinate.is_finite()) {
        return Err(SculptInputError::NonFinitePositions);
    }
    let vertex_count = verts.len() / 3;
    if u32::try_from(vertex_count).is_err()
        || tris
            .len()
            .checked_mul(2)
            .and_then(|count| u32::try_from(count).ok())
            .is_none()
    {
        return Err(SculptInputError::IndexCapacityExceeded);
    }
    if tris.iter().any(|&corner| corner as usize >= vertex_count) {
        return Err(SculptInputError::InvalidTriangleIndex);
    }
    Ok(vertex_count)
}

fn weld_groups(verts: &[f32], vertex_count: usize) -> (Vec<u32>, u32) {
    // A fixed hash keeps group ids identical between runs.
    let mut key_to_group: FxHashMap<(u32, u32, u32), u32> =
        FxHashMap::with_capacity_and_hasher(vertex_count, crate::hash::FxBuildHasher::default());
    let mut vertex_group = vec![0u32; vertex_count];
    let mut group_count = 0u32;
    for (index, point) in verts.as_chunks::<3>().0.iter().enumerate() {
        let key = position_key(*point);
        let group = *key_to_group.entry(key).or_insert_with(|| {
            let next = group_count;
            group_count += 1;
            next
        });
        vertex_group[index] = group;
    }
    (vertex_group, group_count)
}

fn build_member_rows(
    vertex_group: &[u32],
    vertex_count: usize,
    group_count: u32,
) -> (Vec<u32>, Vec<u32>) {
    let mut member_off = vec![0u32; group_count as usize + 1];
    for &group in vertex_group {
        member_off[group as usize + 1] += 1;
    }
    for index in 0..group_count as usize {
        member_off[index + 1] += member_off[index];
    }
    let mut members = vec![0u32; vertex_count];
    let mut member_cursor = member_off.clone();
    for (vertex, &group) in vertex_group.iter().enumerate() {
        let slot = member_cursor[group as usize] as usize;
        members[slot] = vertex as u32;
        member_cursor[group as usize] += 1;
    }
    (member_off, members)
}

fn weld_triangles(tris: &[u32], vertex_group: &[u32]) -> Vec<[u32; 3]> {
    let mut triangles = Vec::with_capacity(tris.len() / 3);
    for triangle in tris.as_chunks::<3>().0 {
        triangles.push([
            vertex_group[triangle[0] as usize],
            vertex_group[triangle[1] as usize],
            vertex_group[triangle[2] as usize],
        ]);
    }
    triangles
}

fn build_adjacency(triangles: &[[u32; 3]], group_count: u32) -> (Vec<u32>, Vec<u32>) {
    // Neighbour rows are per group and sorted, so adjacency is unique and ordered.
    let mut raw_off = vec![0u32; group_count as usize + 1];
    for groups in triangles {
        for (a, b) in [
            (groups[0], groups[1]),
            (groups[1], groups[2]),
            (groups[2], groups[0]),
        ] {
            if a != b {
                raw_off[a as usize + 1] += 1;
                raw_off[b as usize + 1] += 1;
            }
        }
    }
    for index in 0..group_count as usize {
        raw_off[index + 1] += raw_off[index];
    }
    let mut raw = vec![0u32; raw_off[group_count as usize] as usize];
    let mut raw_cursor = raw_off.clone();
    for groups in triangles {
        for (a, b) in [
            (groups[0], groups[1]),
            (groups[1], groups[2]),
            (groups[2], groups[0]),
        ] {
            if a != b {
                raw[raw_cursor[a as usize] as usize] = b;
                raw_cursor[a as usize] += 1;
                raw[raw_cursor[b as usize] as usize] = a;
                raw_cursor[b as usize] += 1;
            }
        }
    }
    let mut adj_off = vec![0u32; group_count as usize + 1];
    let mut adj = Vec::with_capacity(raw.len() / 2 + group_count as usize);
    for group in 0..group_count as usize {
        let row = &mut raw[raw_off[group] as usize..raw_off[group + 1] as usize];
        row.sort_unstable();
        let mut last = u32::MAX;
        for &neighbor in row.iter() {
            if neighbor != last {
                adj.push(neighbor);
                last = neighbor;
            }
        }
        adj_off[group + 1] = adj.len() as u32;
    }
    (adj_off, adj)
}

fn build_incident(triangles: &[[u32; 3]], group_count: u32) -> (Vec<u32>, Vec<u32>) {
    let mut triangle_off = vec![0u32; group_count as usize + 1];
    for triangle in triangles {
        for (slot, &group) in triangle.iter().enumerate() {
            if !triangle[..slot].contains(&group) {
                triangle_off[group as usize + 1] += 1;
            }
        }
    }
    for group in 0..group_count as usize {
        triangle_off[group + 1] += triangle_off[group];
    }
    let mut incident_triangles = vec![0u32; triangle_off[group_count as usize] as usize];
    let mut triangle_cursor = triangle_off.clone();
    for (triangle_index, triangle) in triangles.iter().enumerate() {
        for (slot, &group) in triangle.iter().enumerate() {
            if triangle[..slot].contains(&group) {
                continue;
            }
            let slot = triangle_cursor[group as usize] as usize;
            incident_triangles[slot] = triangle_index as u32;
            triangle_cursor[group as usize] += 1;
        }
    }
    (triangle_off, incident_triangles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_zero_corners_share_welded_adjacency_and_protection_rings() {
        let verts = [
            -0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -0.0, 0.0, 0.0, 1.0, -0.0, -1.0,
            0.0, 0.0,
        ];
        let topology =
            SurfaceTopology::new(&verts, &[0, 1, 2, 3, 4, 5]).expect("valid mesh fixture");
        assert_eq!(topology.group_count(), 4);
        assert_eq!(topology.group_of(0), topology.group_of(3));
        assert_eq!(topology.group_of(2), topology.group_of(4));
        assert_eq!(topology.members(topology.group_of(0)), &[0, 3]);
        assert_eq!(topology.incident_triangles(topology.group_of(0)), &[0, 1]);
        assert_eq!(
            topology.vertex_ring_groups(&[0], 0),
            topology.vertex_ring_groups(&[3], 0),
        );
        assert_eq!(topology.vertex_ring_groups(&[0], 1), Some(vec![0, 1, 2, 3]));
    }

    #[test]
    fn appended_group_without_overlay_rows_has_no_base_neighbors_or_faces() {
        let verts = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mut topology = SurfaceTopology::new(&verts, &[0, 1, 2]).expect("valid mesh fixture");
        let appended = topology.append_group(3);
        topology.set_neighbors(0, vec![1, 2]);
        topology.set_incident(0, vec![0]);
        assert_eq!(topology.neighbors(0), [1, 2].as_slice());
        assert_eq!(topology.incident_triangles(0), [0].as_slice());

        assert!(topology.neighbors(appended).is_empty());
        assert!(topology.incident_triangles(appended).is_empty());
    }

    #[test]
    fn repeated_welded_corners_list_a_face_once() {
        let verts = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let topology = SurfaceTopology::new(&verts, &[0, 1, 2]).expect("valid mesh fixture");
        let repeated = topology.group_of(0);
        assert_eq!(topology.group_of(2), repeated);
        assert_eq!(topology.incident_triangles(repeated), &[0]);
        assert_eq!(topology.neighbors(repeated), &[topology.group_of(1)]);
    }
}
