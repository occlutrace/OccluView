//! The next committed vertex buffer, copied aside while strokes run.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use occluview_core::{Mesh, Vertex};

/// A copy of the committed mesh's vertices, so that the next commit rewrites only the rows its
/// stroke changed. Copying a dense scan at the stroke end made the next stroke wait for it.
#[derive(Default)]
pub struct StandbyVertices {
    /// The mesh being copied and the thread copying it.
    copy: Option<(Arc<Mesh>, JoinHandle<Vec<Vertex>>)>,
    /// One bit per vertex id changed since the copied mesh was committed.
    changed: Vec<u64>,
}

impl StandbyVertices {
    /// Start copying `mesh`, the mesh just committed.
    pub(in crate::sculpt) fn arm(&mut self, mesh: &Arc<Mesh>) {
        let source = Arc::clone(mesh);
        self.changed.clear();
        self.copy = thread::Builder::new()
            .name("occluview-sculpt-standby".to_owned())
            .spawn(move || duplicate(&source))
            .ok()
            .map(|thread| (Arc::clone(mesh), thread));
    }

    /// Record vertex ids whose rows no longer match the committed mesh.
    pub(in crate::sculpt) fn note(&mut self, ids: impl IntoIterator<Item = usize>) {
        for id in ids {
            let word = id / 64;
            if word >= self.changed.len() {
                self.changed.resize(word + 1, 0);
            }
            self.changed[word] |= 1 << (id % 64);
        }
    }

    /// The vertices of the next mesh: those of `mesh` with every noted row, and every row past
    /// its end up to `len`, read from `row`. Waits for the copy, or makes it here when none of
    /// this mesh was started.
    pub(in crate::sculpt) fn take(
        &mut self,
        mesh: &Arc<Mesh>,
        len: usize,
        row: impl Fn(usize) -> Vertex,
    ) -> Vec<Vertex> {
        let mut vertices = match self.copy.take() {
            Some((of, thread)) if Arc::ptr_eq(&of, mesh) => {
                thread.join().unwrap_or_else(|_| duplicate(mesh))
            }
            _ => duplicate(mesh),
        };
        let committed = vertices.len().min(len);
        for (word, mut bits) in std::mem::take(&mut self.changed).into_iter().enumerate() {
            while bits != 0 {
                let id = word * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if id < committed {
                    vertices[id] = row(id);
                }
            }
        }
        vertices.truncate(committed);
        vertices.extend((committed..len).map(row));
        vertices
    }
}

/// `mesh`'s vertices with room for the rows a remeshing stroke appends.
fn duplicate(mesh: &Mesh) -> Vec<Vertex> {
    let source = mesh.vertices();
    let mut vertices = Vec::with_capacity(source.len() + source.len() / 16);
    vertices.extend_from_slice(source);
    vertices
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn mesh() -> Arc<Mesh> {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::Y].map(Vertex::at);
        Arc::new(Mesh::new(None, corners.to_vec(), vec![0, 1, 2]).expect("triangle"))
    }

    #[test]
    fn takes_the_committed_rows_with_noted_and_appended_ones_rewritten() {
        let mesh = mesh();
        let moved = Vertex::at(Vec3::new(5.0, 5.0, 5.0));
        // Armed on this mesh, on another one, and not at all: the rows are the same.
        for armed in [Some(Arc::clone(&mesh)), Some(self::mesh()), None] {
            let mut standby = StandbyVertices::default();
            if let Some(armed) = armed {
                standby.arm(&armed);
            }
            standby.note([1, 4]);

            let rows = standby.take(&mesh, 5, |_| moved);

            let [first, _, third] = [0, 1, 2].map(|id| mesh.vertices()[id]);
            assert_eq!(rows, [first, moved, third, moved, moved]);
            // What was noted is spent with the copy.
            assert_eq!(standby.take(&mesh, 3, |_| moved), mesh.vertices());
        }
    }
}
