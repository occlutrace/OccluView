//! A picking tree that follows live sculpt geometry without rebuilding over the whole mesh.

use glam::Vec3;

use super::bvh::{BvhHit, BvhLinks, DirtyVertexRay, TriangleBvh};
use super::{LiveRayPick, Mesh, MeshKind, Vertex};

/// Appended triangles a ray tests one by one before the tail tree is rebuilt over them.
const MAX_LOOSE_TRIANGLES: usize = 4_096;

#[derive(Debug)]
struct Part {
    bvh: TriangleBvh,
    links: BvhLinks,
    /// First triangle ordinal this part covers; it covers `bvh.triangle_count()` in a row.
    first: usize,
}

impl Part {
    fn new(bvh: TriangleBvh, first: usize) -> Self {
        let links = bvh.links(first);
        Self { bvh, links, first }
    }

    fn end(&self) -> usize {
        self.first + self.bvh.triangle_count()
    }

    fn refit(&mut self, vertices: &[Vertex], indices: &[u32], triangles: &[usize]) {
        self.bvh
            .refit_triangles(&mut self.links, vertices, indices, triangles);
    }
}

/// Picking over geometry that moves and grows under a brush.
///
/// Moved triangles update the boxes above them, triangles appended by remeshing get a tree of
/// their own, so upkeep costs what changed and not the size of the mesh.
#[derive(Debug)]
pub struct LivePickTree {
    main: Part,
    tail: Option<Part>,
}

impl LivePickTree {
    /// Start from the mesh's picking tree, building it if needed; `None` for a point cloud.
    #[must_use]
    pub fn new(mesh: &Mesh) -> Option<Self> {
        if mesh.kind != MeshKind::TriangleMesh || mesh.indices.is_empty() {
            return None;
        }
        mesh.warm_bvh();
        let bvh = mesh.bvh.get()?.clone();
        Some(Self {
            main: Part::new(bvh, 0),
            tail: None,
        })
    }

    fn covered(&self) -> usize {
        self.tail
            .as_ref()
            .map_or_else(|| self.main.end(), Part::end)
    }

    fn rebuild_tail(&mut self, vertices: &[Vertex], indices: &[u32]) {
        let first = self.main.end();
        self.tail = (indices.len() / 3 > first)
            .then(|| Part::new(TriangleBvh::build_tail(vertices, indices, first), first));
    }

    /// Take in the `changed` triangles. On return `changed` holds only the appended triangles
    /// no tree covers yet, which [`Self::pick`] must be given.
    pub fn absorb(&mut self, vertices: &[Vertex], indices: &[u32], changed: &mut Vec<usize>) {
        changed.sort_unstable();
        changed.dedup();
        self.main.refit(vertices, indices, changed);
        if let Some(tail) = self.tail.as_mut() {
            tail.refit(vertices, indices, changed);
        }
        let covered = self.covered();
        let live = indices.len() / 3;
        changed.retain(|&triangle| triangle >= covered && triangle < live);
        let tail_len = covered - self.main.end();
        if changed.len() > MAX_LOOSE_TRIANGLES.max(tail_len / 4) {
            self.rebuild_tail(vertices, indices);
            changed.clear();
        }
    }

    /// Nearest hit passing `keep` against the live arrays. `query` carries the live indices,
    /// without which nothing is hit, and as its dirty triangles what [`Self::absorb`] left.
    pub fn pick<K>(&self, query: LiveRayPick<'_>, keep: K) -> Option<(usize, Vec3)>
    where
        K: Fn(Vec3) -> bool,
    {
        let LiveRayPick {
            vertices,
            dirty_triangles: loose,
            indices,
            origin,
            direction,
        } = query;
        let indices = indices.filter(|indices| indices.len().is_multiple_of(3))?;
        let ray = |dirty| DirtyVertexRay {
            query: LiveRayPick::new(vertices, dirty, origin, direction).with_indices(indices),
            indices,
        };
        let main = self.main.bvh.pick_with_dirty_vertices(ray(loose), &keep);
        let tail = self
            .tail
            .as_ref()
            .and_then(|tail| tail.bvh.pick_with_dirty_vertices(ray(&[]), &keep));
        let hit = match (main, tail) {
            (Some(main), Some(tail)) => Some(if tail.distance < main.distance {
                tail
            } else {
                main
            }),
            (main, tail) => main.or(tail),
        };
        hit.map(
            |BvhHit {
                 triangle_index,
                 point,
                 ..
             }| (triangle_index, point),
        )
    }

    /// Give `mesh` this tree as its picking tree, so a finished stroke builds nothing from
    /// scratch. `false` when `mesh` does not hold `indices`, the list this tree follows.
    /// A mesh that already has a tree keeps it.
    pub fn install(&mut self, mesh: &Mesh, indices: &[u32], loose: &mut Vec<usize>) -> bool {
        if mesh.indices != indices {
            return false;
        }
        if !loose.is_empty() || self.covered() < indices.len() / 3 {
            self.rebuild_tail(&mesh.vertices, indices);
            loose.clear();
        }
        if !mesh.bvh_is_ready() {
            let tree = self
                .main
                .bvh
                .joined(self.tail.as_ref().map(|tail| &tail.bvh));
            // Another thread may have built one meanwhile; either tree is correct.
            drop(mesh.bvh.set(tree));
        }
        true
    }
}

#[cfg(test)]
mod tests;
