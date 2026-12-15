use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread;

use occluview_core::{Mesh, Vertex};

use super::{prepare_bridge_split_source, BridgeSplitSourceCache, SOURCE_CACHE_CAPACITY};

fn lock(cache: &Mutex<BridgeSplitSourceCache>) -> MutexGuard<'_, BridgeSplitSourceCache> {
    cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[expect(
    clippy::expect_used,
    reason = "preparation of the fixed fixture must succeed"
)]
#[test]
fn source_cache_reuses_each_prepared_source_across_source_switches() {
    let source = Arc::new(mesh_with_redundant_degenerate_face("A"));
    let alternate = Arc::new(mesh_with_redundant_degenerate_face("B"));
    let cache = Mutex::new(BridgeSplitSourceCache::default());

    let first =
        BridgeSplitSourceCache::get_or_prepare(&cache, &source, prepare_bridge_split_source)
            .expect("prepared source");
    let other =
        BridgeSplitSourceCache::get_or_prepare(&cache, &alternate, prepare_bridge_split_source)
            .expect("alternate source");
    let second =
        BridgeSplitSourceCache::get_or_prepare(&cache, &source, prepare_bridge_split_source)
            .expect("cached source");

    assert!(!Arc::ptr_eq(&first, &other));
    assert!(Arc::ptr_eq(&first, &second));
}

#[expect(
    clippy::expect_used,
    reason = "preparation of the fixed fixture must succeed"
)]
#[test]
fn source_cache_remembers_open_surface_preparation() {
    let source = Arc::new(open_triangle("surface"));
    let geometry_id = source.geometry_id();
    let cache = Mutex::new(BridgeSplitSourceCache::default());

    BridgeSplitSourceCache::get_or_prepare(&cache, &source, prepare_bridge_split_source)
        .expect("open surface is eligible for the surface fallback");
    let cache = lock(&cache);
    assert!(cache.entries.contains_key(&geometry_id));
    assert!(cache.recency.contains(&geometry_id));
}

#[test]
fn source_cache_evicts_the_least_recently_used_source_at_capacity() {
    let cache = Mutex::new(BridgeSplitSourceCache::default());
    let sources: Vec<Arc<Mesh>> = (0..=SOURCE_CACHE_CAPACITY)
        .map(|index| Arc::new(open_triangle(&format!("source-{index}"))))
        .collect();

    for source in &sources {
        let Ok(prepared) =
            BridgeSplitSourceCache::get_or_prepare(&cache, source, prepare_bridge_split_source)
        else {
            panic!("fixture must prepare");
        };
        drop(prepared);
    }

    let cache = lock(&cache);
    assert_eq!(cache.entries.len(), SOURCE_CACHE_CAPACITY);
    assert_eq!(cache.recency.len(), SOURCE_CACHE_CAPACITY);
    assert!(!cache.entries.contains_key(&sources[0].geometry_id()));
    assert!(cache
        .entries
        .contains_key(&sources[SOURCE_CACHE_CAPACITY].geometry_id()));
}

#[test]
fn source_cache_prepares_again_after_a_vertex_edit_keeps_the_topology() {
    let source = Arc::new(open_triangle("sculpted"));
    let cache = Mutex::new(BridgeSplitSourceCache::default());
    let Ok(first) =
        BridgeSplitSourceCache::get_or_prepare(&cache, &source, prepare_bridge_split_source)
    else {
        panic!("fixture must prepare");
    };

    let mut vertices = source.vertices().to_vec();
    vertices[0].position[2] += 0.5;
    let Some(sculpted) = source.with_sculpted_vertices(vertices) else {
        panic!("position-only edit must preserve the vertex count");
    };
    assert_eq!(sculpted.topology_id(), source.topology_id());
    assert_ne!(sculpted.geometry_id(), source.geometry_id());
    let sculpted = Arc::new(sculpted);
    let Ok(second) =
        BridgeSplitSourceCache::get_or_prepare(&cache, &sculpted, prepare_bridge_split_source)
    else {
        panic!("fixture must prepare");
    };

    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(lock(&cache).entries.len(), 2);
}

#[test]
fn a_new_source_does_not_wait_for_abandoned_preparation() {
    let cache = Mutex::new(BridgeSplitSourceCache::default());
    let source = Arc::new(open_triangle("old"));
    let next = Arc::new(open_triangle("next"));
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (next_tx, next_rx) = mpsc::channel();
    let (old_started, reached_next) = thread::scope(|scope| {
        let cache = &cache;
        scope.spawn(move || {
            let _ = BridgeSplitSourceCache::get_or_prepare(cache, &source, |mesh| {
                let _ = started_tx.send(());
                let _ = release_rx.recv_timeout(std::time::Duration::from_secs(5));
                prepare_bridge_split_source(mesh)
            });
        });
        let old_started = started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .is_ok();
        scope.spawn(move || {
            let _ = BridgeSplitSourceCache::get_or_prepare(cache, &next, |mesh| {
                let _ = next_tx.send(());
                prepare_bridge_split_source(mesh)
            });
        });
        let reached_next = next_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .is_ok();
        let _ = release_tx.send(());
        (old_started, reached_next)
    });
    assert!(old_started, "the first preparation did not reach its gate");
    assert!(
        reached_next,
        "source preparation serialized the replacement job"
    );
}

#[expect(clippy::expect_used, reason = "fixed indices form a valid mesh")]
fn mesh_with_redundant_degenerate_face(name: &str) -> Mesh {
    let vertices = vec![
        Vertex::at([0.0, 0.0, 1.0].into()),
        Vertex::at([0.0, 0.0, -1.0].into()),
        Vertex::at([1.0, 0.0, 0.0].into()),
        Vertex::at([0.0, 1.0, 0.0].into()),
        Vertex::at([-1.0, 0.0, 0.0].into()),
        Vertex::at([0.0, -1.0, 0.0].into()),
    ];
    let mut indices = vec![
        0, 2, 3, 0, 3, 4, 0, 4, 5, 0, 5, 2, 1, 3, 2, 1, 4, 3, 1, 5, 4, 1, 2, 5,
    ];
    indices.extend([0, 0, 1]);
    Mesh::new(Some(name.to_string()), vertices, indices).expect("indexed fixture")
}

#[expect(clippy::expect_used, reason = "fixed indices form a valid mesh")]
fn open_triangle(name: &str) -> Mesh {
    Mesh::new(
        Some(name.to_string()),
        vec![
            Vertex::at([0.0, 0.0, 0.0].into()),
            Vertex::at([1.0, 0.0, 0.0].into()),
            Vertex::at([0.0, 1.0, 0.0].into()),
        ],
        vec![0, 1, 2],
    )
    .expect("open triangle fixture")
}

#[test]
fn source_cache_hit_promotes_the_source_ahead_of_eviction() {
    let cache = Mutex::new(BridgeSplitSourceCache::default());
    let sources: Vec<Arc<Mesh>> = (0..=SOURCE_CACHE_CAPACITY)
        .map(|index| Arc::new(open_triangle(&format!("source-{index}"))))
        .collect();

    let Ok(first) =
        BridgeSplitSourceCache::get_or_prepare(&cache, &sources[0], prepare_bridge_split_source)
    else {
        panic!("fixture must prepare");
    };
    for source in &sources[1..SOURCE_CACHE_CAPACITY] {
        let Ok(prepared) =
            BridgeSplitSourceCache::get_or_prepare(&cache, source, prepare_bridge_split_source)
        else {
            panic!("fixture must prepare");
        };
        drop(prepared);
    }

    let Ok(cached) =
        BridgeSplitSourceCache::get_or_prepare(&cache, &sources[0], prepare_bridge_split_source)
    else {
        panic!("fixture must prepare");
    };
    assert!(Arc::ptr_eq(&first, &cached));
    drop((first, cached));
    let Ok(next) = BridgeSplitSourceCache::get_or_prepare(
        &cache,
        &sources[SOURCE_CACHE_CAPACITY],
        prepare_bridge_split_source,
    ) else {
        panic!("fixture must prepare");
    };
    drop(next);

    let cache = lock(&cache);
    assert_eq!(cache.entries.len(), SOURCE_CACHE_CAPACITY);
    assert!(cache.entries.contains_key(&sources[0].geometry_id()));
    assert!(!cache.entries.contains_key(&sources[1].geometry_id()));
    assert!(cache
        .entries
        .contains_key(&sources[SOURCE_CACHE_CAPACITY].geometry_id()));
}
