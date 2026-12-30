//! Bounded cache of prepared bridge-split sources keyed by mesh geometry and placement shape.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use glam::Affine3A;
use occluview_core::Mesh;
#[cfg(test)]
use occluview_mesh_edit::prepare_bridge_split_source;
use occluview_mesh_edit::{CoreBridgeSplitError, PreparedBridgeSplitSource};

use super::state::BridgeSplitToolError;

const SOURCE_CACHE_CAPACITY: usize = 8;

/// Entries of a placement's 3x3 linear part.
const LINEAR_ENTRIES: usize = 9;

/// Geometry id and the bits of the placement's linear part, which sizes import rims in mm.
type SourceKey = (u64, [u32; LINEAR_ENTRIES]);

/// Key by geometry id: sculpting moves vertices without changing topology.
fn source_key(source: &Mesh, transform: Affine3A) -> SourceKey {
    let linear = transform.matrix3.to_cols_array().map(f32::to_bits);
    (source.geometry_id(), linear)
}

#[derive(Default)]
pub(super) struct BridgeSplitSourceCache {
    entries: BTreeMap<SourceKey, Arc<PreparedBridgeSplitSource>>,
    recency: VecDeque<SourceKey>,
}

impl BridgeSplitSourceCache {
    /// Prepared source for `source` placed by `transform`; a concurrent miss may prepare
    /// twice and keeps the first stored entry.
    pub(super) fn get_or_prepare(
        cache: &Mutex<Self>,
        source: &Arc<Mesh>,
        transform: Affine3A,
        prepare: impl FnOnce(
            Arc<Mesh>,
            Affine3A,
        ) -> Result<PreparedBridgeSplitSource, CoreBridgeSplitError>,
    ) -> Result<Arc<PreparedBridgeSplitSource>, BridgeSplitToolError> {
        let key = source_key(source, transform);
        {
            let mut cache = cache
                .lock()
                .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
            if let Some(prepared) = cache.entries.get(&key) {
                let prepared = Arc::clone(prepared);
                cache.touch(key);
                return Ok(prepared);
            }
        }

        let prepared =
            Arc::new(prepare(Arc::clone(source), transform).map_err(BridgeSplitToolError::from)?);
        let mut cache = cache
            .lock()
            .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
        if let Some(existing) = cache.entries.get(&key) {
            let existing = Arc::clone(existing);
            cache.touch(key);
            return Ok(existing);
        }
        cache.entries.insert(key, Arc::clone(&prepared));
        cache.touch(key);
        while cache.recency.len() > SOURCE_CACHE_CAPACITY {
            if let Some(evicted) = cache.recency.pop_front() {
                cache.entries.remove(&evicted);
            }
        }
        Ok(prepared)
    }

    fn touch(&mut self, key: SourceKey) {
        if let Some(position) = self.recency.iter().position(|&entry| entry == key) {
            self.recency.remove(position);
        }
        self.recency.push_back(key);
    }
}

#[cfg(test)]
mod tests;
