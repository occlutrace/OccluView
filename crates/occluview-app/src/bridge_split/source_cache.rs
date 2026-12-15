use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use occluview_core::Mesh;
use occluview_mesh_edit::{CoreBridgeSplitError, PreparedBridgeSplitSource};
#[cfg(test)]
use occluview_mesh_edit::prepare_bridge_split_source;

use super::state::BridgeSplitToolError;

/// Prepared sources kept per worker, keyed by geometry id.
const SOURCE_CACHE_CAPACITY: usize = 8;

/// Prepared sources for one worker, keyed by geometry id with least-recently-used eviction.
#[derive(Default)]
pub(super) struct BridgeSplitSourceCache {
    entries: BTreeMap<u64, Arc<PreparedBridgeSplitSource>>,
    recency: VecDeque<u64>,
}

impl BridgeSplitSourceCache {
    /// Prepared source for `source`, keyed by geometry id. The cache lock is
    /// released while `prepare` runs, so a concurrent miss can prepare the same
    /// source twice; the first stored entry is kept.
    pub(super) fn get_or_prepare(
        cache: &Mutex<Self>,
        source: &Arc<Mesh>,
        prepare: impl FnOnce(Arc<Mesh>) -> Result<PreparedBridgeSplitSource, CoreBridgeSplitError>,
    ) -> Result<Arc<PreparedBridgeSplitSource>, BridgeSplitToolError> {
        // Keyed by geometry id rather than topology id: sculpting moves vertices
        // without changing the topology, so a cached source must not be reused.
        let geometry_id = source.geometry_id();
        {
            let mut cache = cache
                .lock()
                .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
            if let Some(prepared) = cache.entries.get(&geometry_id) {
                let prepared = Arc::clone(prepared);
                cache.touch(geometry_id);
                return Ok(prepared);
            }
        }

        let prepared = Arc::new(prepare(Arc::clone(source)).map_err(BridgeSplitToolError::from)?);
        let mut cache = cache
            .lock()
            .map_err(|_| BridgeSplitToolError::WorkerStopped)?;
        if let Some(existing) = cache.entries.get(&geometry_id) {
            let existing = Arc::clone(existing);
            cache.touch(geometry_id);
            return Ok(existing);
        }
        cache.entries.insert(geometry_id, Arc::clone(&prepared));
        cache.touch(geometry_id);
        while cache.recency.len() > SOURCE_CACHE_CAPACITY {
            if let Some(evicted) = cache.recency.pop_front() {
                cache.entries.remove(&evicted);
            }
        }
        Ok(prepared)
    }

    fn touch(&mut self, geometry_id: u64) {
        if let Some(position) = self.recency.iter().position(|&id| id == geometry_id) {
            self.recency.remove(position);
        }
        self.recency.push_back(geometry_id);
    }
}

#[cfg(test)]
mod tests;
