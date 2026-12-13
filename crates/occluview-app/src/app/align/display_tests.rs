#![allow(clippy::expect_used, clippy::panic, clippy::float_cmp)]

use super::*;
use crate::app::app_test_support::{named_scene, push_named_layer, test_app};
use crate::app::OccluViewApp;
use occluview_core::OverlayKind;

/// An app holding a named pair of scans, so the display helpers that speak
/// about "the other layer" have one.
fn app_with_a_pair(name: &str) -> (OccluViewApp, SceneMeshId, SceneMeshId) {
    let mut app = test_app(name);
    let mut scene = named_scene("lower", 0.0);
    let fixed = scene.meshes()[0].id();
    let moving = push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    app.workspace.scenes[0].tools.align.tool.arm();
    app.workspace.scenes[0]
        .tools
        .align
        .tool
        .imply_pair(&[moving, fixed]);
    (app, moving, fixed)
}

/// One layer's entry in the document's scene.
fn layer_entry(app: &OccluViewApp, layer: SceneMeshId) -> &occluview_core::SceneMesh {
    app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .meshes()
        .iter()
        .find(|entry| entry.id() == layer)
        .expect("the layer")
}

/// A measurement lives on the overlay channel, never in the mesh's colours.
#[test]
fn an_overlay_never_touches_the_cpu_mesh() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-overlay-cpu-mesh");
    let measured = [200u8, 40, 40, 255];

    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![measured; 3], AlignOverlay::Map),
        "the map attaches to a layer whose vertex count it matches"
    );

    assert_eq!(
        layer_entry(&app, moving)
            .overlay_colors()
            .map(|colors| colors.as_slice()),
        Some(&[measured; 3][..]),
        "the measurement belongs to the overlay channel"
    );
    assert_eq!(
        layer_entry(&app, moving).overlay_kind(),
        Some(OverlayKind::Measured),
        "and the channel says the colours are a reading, not paint"
    );
    assert!(
        layer_entry(&app, moving)
            .mesh
            .vertices()
            .iter()
            .all(|vertex| vertex.color == [255, 255, 255, 255]),
        "the scan's own vertex colours must be untouched: they are what an \
         export writes and what the scan shows with the map off"
    );

    // The upload and the teardown must leave the mesh alone as well.
    let _ = app
        .active_context()
        .expect("live test scene")
        .push_deviation_colors();
    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();
    assert!(layer_entry(&app, moving).overlay_colors().is_none());
    assert!(
        layer_entry(&app, moving)
            .mesh
            .vertices()
            .iter()
            .all(|vertex| vertex.color == [255, 255, 255, 255]),
        "showing and hiding a map must not leave the measurement in the mesh"
    );
}

/// Re-colouring edits the live scene in place. The scene handle and layer ids
/// survive.
#[test]
fn showing_and_hiding_an_overlay_never_replaces_the_scene() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-overlay-scene-identity");
    let scene_before = Arc::as_ptr(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("a scene"),
    );
    let ids_before: Vec<SceneMeshId> = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .meshes()
        .iter()
        .map(occluview_core::SceneMesh::id)
        .collect();

    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[9, 9, 9, 255]; 3], AlignOverlay::Map));
    assert_eq!(
        Arc::as_ptr(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("a scene")
        ),
        scene_before,
        "re-colouring must edit the live scene, not install a new one"
    );
    let ids_after: Vec<SceneMeshId> = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .meshes()
        .iter()
        .map(occluview_core::SceneMesh::id)
        .collect();
    assert_eq!(ids_after, ids_before, "and it must not rebuild the layers");

    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();
    assert_eq!(
        Arc::as_ptr(
            app.workspace.scenes[0]
                .document
                .scene
                .as_ref()
                .expect("a scene")
        ),
        scene_before,
        "taking the map down is an in-place edit too"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("a scene")
            .meshes()
            .iter()
            .all(|entry| entry.overlay_colors().is_none()),
        "every layer's colours are back"
    );
}

/// An attached overlay records what its colours mean, and the teardown acts
/// on that record.
#[test]
fn every_attached_overlay_says_what_it_is() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-overlay-kind");

    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 3], AlignOverlay::Marks));
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Marks
    );
    assert_eq!(
        layer_entry(&app, moving).overlay_kind(),
        Some(OverlayKind::Paint),
        "markings are paint over the scan, not a reading"
    );

    // A map drawn for an older pose is stale; the markings are not.
    app.active_context()
        .expect("live test scene")
        .invalidate_deviation_map("the scan moved");
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Marks,
        "a stale-map drop must not take the brush's preview down"
    );
    assert!(
        app.active_context()
            .expect("live test scene")
            .align_overlay_is_up(),
        "the marking colours are still on screen"
    );

    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[4, 5, 6, 255]; 3], AlignOverlay::Map));
    app.active_context()
        .expect("live test scene")
        .invalidate_deviation_map("the scan moved");
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing,
        "a map is what the drop is for"
    );
    assert!(!app
        .active_context()
        .expect("live test scene")
        .align_overlay_is_up());
    assert!(layer_entry(&app, moving).overlay_colors().is_none());
}

/// Re-colouring overwrites the scratch array. The scratch dies with the overlay.
#[test]
fn the_upload_buffer_is_repainted_not_rebuilt() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-upload-buffer");
    let mesh = layer_entry(&app, moving).mesh.clone();

    let first = app.workspace.scenes[0]
        .tools
        .align
        .painted
        .repaint(&mesh, &[[1, 2, 3, 255]; 3])
        .expect("the array matches the mesh");
    let first_at = first.as_ptr();
    assert!(app.workspace.scenes[0].tools.align.painted.has_slot_for(&mesh, 3));

    let second = app.workspace.scenes[0]
        .tools
        .align
        .painted
        .repaint(&mesh, &[[4, 5, 6, 255]; 3])
        .expect("the array matches the mesh");
    assert_eq!(
        second.as_ptr(),
        first_at,
        "a re-colour must overwrite the array, not allocate another"
    );
    assert!(second.iter().all(|vertex| vertex.color == [4, 5, 6, 255]));

    // The brush's sparse path rewrites what it touched and leaves the rest
    // of the array as the last re-colour left it. A patch that rebuilt the
    // array would blank the rest of the scan's painted region.
    let patched = app.workspace.scenes[0]
        .tools
        .align
        .painted
        .patch(&mesh, &[[9, 9, 9, 255]; 3], &[1])
        .expect("a sorted touched list inside the mesh");
    assert_eq!(
        patched.as_ptr(),
        first_at,
        "the sparse path reuses the array"
    );
    assert_eq!(patched[1].color, [9, 9, 9, 255]);
    assert_eq!(
        patched[0].color,
        [4, 5, 6, 255],
        "a vertex the dab did not touch keeps the colour the last repaint left"
    );

    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();
    assert!(
        !app.workspace.scenes[0].tools.align.painted.has_slot_for(&mesh, 3),
        "dropping the overlay must drop the scratch buffer with it"
    );
}

/// Clearing an overlay also un-ghosts the companion, drops the stats and
/// queues the upload.
#[test]
fn clearing_an_overlay_also_repairs_stale_display_bookkeeping() {
    let (mut app, moving, fixed) = app_with_a_pair("align-overlay-clear-bookkeeping");
    let own_opacity = layer_entry(&app, fixed).opacity;

    // Nothing was up, so nothing has to reach the GPU.
    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();
    assert!(
        !app.workspace.scenes[0].tools.align.deviation_push_pending,
        "a clear with no overlay must not queue an upload"
    );

    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[7, 7, 7, 255]; 3], AlignOverlay::Map));
    app.active_context()
        .expect("live test scene")
        .ghost_other_layer();
    assert!(
        !app.workspace.scenes[0].tools.align.ghosted.is_empty(),
        "the companion scan is faded while the map is up"
    );

    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();

    assert!(app.workspace.scenes[0]
        .tools
        .align
        .overlay_colors
        .is_empty());
    assert!(
        app.workspace.scenes[0].tools.align.ghosted.is_empty(),
        "the faded companion must come back with the map"
    );
    assert_eq!(
        layer_entry(&app, fixed).opacity,
        own_opacity,
        "and at its own opacity, not the ghost's"
    );
    assert!(
        app.workspace.scenes[0].tools.align.deviation_stats.is_none(),
        "the panel must not keep showing the dropped measurement's numbers"
    );
    assert!(
        app.workspace.scenes[0].tools.align.deviation_push_pending,
        "the layers' own colours still have to reach the GPU"
    );
    assert!(
        app.workspace.scenes[0]
            .document
            .scene
            .as_ref()
            .expect("a scene")
            .meshes()
            .iter()
            .all(|entry| entry.overlay_colors().is_none()),
        "no layer is left carrying the dropped colours"
    );
}

/// A sparse upload that the renderer refuses is not reported as success.
#[test]
fn a_rejected_sparse_overlay_upload_is_not_reported_as_success() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-sparse-reject");
    assert!(
        app.active_context()
            .expect("live test scene")
            .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 3], AlignOverlay::Marks),
        "the preview has to be up before a sparse write can be attempted"
    );
    assert!(
        app.workspace.scenes[0].render.live_viewport.is_none(),
        "the fixture has no GPU viewport, so the write must be refused"
    );

    let applied = app
        .active_context()
        .expect("live test scene")
        .patch_overlay_colors(moving, &[0, 1, 2], &[[9, 9, 9, 255]; 3]);

    assert!(
        !applied,
        "a sparse overlay write with nowhere to land must report failure"
    );
    assert!(
        app.workspace.scenes[0].tools.align.deviation_push_pending,
        "and the full repaint stays owed, so the colours are not silently lost"
    );
}

/// A malformed sparse write is refused before it mutates the scratch.
#[test]
fn a_malformed_sparse_overlay_write_does_not_mutate_the_scratch() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-sparse-malformed");

    // Establish the scratch through the full repaint path.
    let mesh = layer_entry(&app, moving).mesh.clone();
    app.workspace.scenes[0]
        .tools
        .align
        .painted
        .repaint(&mesh, &[[1, 2, 3, 255]; 3])
        .expect("the array matches the mesh");
    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[1, 2, 3, 255]; 3], AlignOverlay::Marks));

    // An unsorted touched list is malformed: the renderer's sparse writer
    // coalesces ordered runs, so it must be refused, not reordered.
    let applied = app
        .active_context()
        .expect("live test scene")
        .patch_overlay_colors(moving, &[2, 0], &[[9, 9, 9, 255]; 2]);

    assert!(!applied, "an unsorted touched list must be refused");
    let scratch = app.workspace.scenes[0]
        .tools
        .align
        .painted
        .repaint(&mesh, &[[1, 2, 3, 255]; 3])
        .expect("the scratch is still addressable");
    assert!(
        scratch.iter().all(|vertex| vertex.color == [1, 2, 3, 255]),
        "the rejected write must leave the scratch exactly as it was"
    );
}

/// The fade is drawn, never written into the scene.
#[test]
fn the_map_fade_is_drawn_not_written_into_the_scene() {
    let (mut app, moving, fixed) = app_with_a_pair("align-fade-is-display");
    let own = layer_entry(&app, fixed).opacity;
    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[7, 7, 7, 255]; 3], AlignOverlay::Map));
    app.active_context()
        .expect("live test scene")
        .ghost_other_layer();

    assert_eq!(
        layer_entry(&app, fixed).opacity,
        own,
        "the scene keeps the scan's own opacity"
    );
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("a scene");
    let drawn = |app: &mut OccluViewApp, scene: &occluview_core::Scene, layer: SceneMeshId| {
        let index = scene
            .meshes()
            .iter()
            .position(|entry| entry.id() == layer)
            .expect("layer");
        app.active_context()
            .expect("live test scene")
            .prepared_scene_updates(scene)[index]
            .uniform
            .opacity
    };
    assert!(
        drawn(&mut app, &scene, fixed) < own,
        "while the map is up the other scan is drawn faded"
    );
    assert_eq!(
        drawn(&mut app, &scene, moving),
        layer_entry(&app, moving).opacity
    );

    drop(scene);
    app.active_context()
        .expect("live test scene")
        .clear_deviation_overlay();
    let scene = app.workspace.scenes[0]
        .document
        .scene
        .clone()
        .expect("a scene");
    assert_eq!(
        drawn(&mut app, &scene, fixed),
        own,
        "and drawn at its own opacity again after"
    );
}

/// Any scene install drops a measured map it carries. A copy restored from
/// history (Ctrl+Z, redo, Cancel then Ctrl+Z) has no tool state left that
/// would ever remove it.
#[test]
fn a_map_carried_into_a_scene_install_is_not_left_on_screen() {
    let (mut app, moving, _fixed) = app_with_a_pair("align-map-not-restored");
    assert!(app
        .active_context()
        .expect("live test scene")
        .attach_overlay_colors(moving, vec![[7, 7, 7, 255]; 3], AlignOverlay::Map));
    let snapshot = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .as_ref()
        .clone();
    assert_eq!(
        snapshot
            .meshes()
            .iter()
            .find(|entry| entry.id() == moving)
            .and_then(occluview_core::SceneMesh::overlay_kind),
        Some(OverlayKind::Measured),
        "the snapshot carries the map, as a history step taken now would"
    );

    app.active_context()
        .expect("live test scene")
        .set_scene(snapshot, false);

    assert_eq!(layer_entry(&app, moving).overlay_kind(), None);
    assert_eq!(
        app.workspace.scenes[0].tools.align.overlay,
        AlignOverlay::Nothing
    );
}

/// Cancel puts back a scan added during the session.
#[test]
fn cancel_puts_back_a_scan_added_during_the_session() {
    let mut app = test_app("align-cancel-arrival");
    let mut scene = named_scene("lower", 0.0);
    push_named_layer(&mut scene, "upper", 5.0);
    app.workspace.scenes[0].document.scene = Some(Arc::new(scene));
    let ctx = egui::Context::default();
    app.active_context()
        .expect("live test scene")
        .arm_align_tool(&ctx);

    let mut next = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .as_ref()
        .clone();
    let added = push_named_layer(&mut next, "rescan", 9.0);
    app.active_context()
        .expect("live test scene")
        .set_scene(next, false);
    let arrived = layer_entry(&app, added).transform;

    let mut moved = app.workspace.scenes[0]
        .document
        .scene
        .as_ref()
        .expect("a scene")
        .as_ref()
        .clone();
    for entry in moved.meshes_mut() {
        if entry.id() == added {
            entry.transform = glam::Affine3A::from_translation(glam::Vec3::new(3.0, -2.0, 1.0))
                * entry.transform;
        }
    }
    app.active_context()
        .expect("live test scene")
        .set_scene(moved, false);
    assert_ne!(layer_entry(&app, added).transform, arrived);

    app.active_context()
        .expect("live test scene")
        .cancel_align_session(&ctx);
    assert_eq!(layer_entry(&app, added).transform, arrived);
}
