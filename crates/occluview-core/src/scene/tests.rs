use std::sync::Arc;

use glam::{Affine3A, Vec3};

use crate::mesh::{Mesh, MeshTexture, Vertex};
use crate::test_support::{quad_mesh, simple_triangle_mesh, two_triangle_mesh};
use crate::units::{SourceUnit, UnitConfidence, UnitInterpretation};

use super::*;

fn colored_tri() -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_color([120, 80, 70, 255]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)).with_color([121, 81, 71, 255]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_color([122, 82, 72, 255]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid colored mesh")
}

fn textured_tri() -> Mesh {
    let mut mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)).with_uv([1.0, 0.0]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid textured mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![120, 80, 70, 255]));
    mesh
}

#[test]
fn scene_public_surface_stays_reexported_from_core_root_and_scene_module() {
    use crate::{
        Scene as RootScene, SceneMesh as RootSceneMesh, SceneMeshId as RootSceneMeshId,
        DEFAULT_UNTEXTURED_MESH_TINT as ROOT_DEFAULT_UNTEXTURED_MESH_TINT,
    };

    let mut scene = RootScene::new();
    let layer = RootSceneMesh::new(Mesh::empty());
    let layer_id: RootSceneMeshId = layer.id();
    let _ = layer_id.get();

    scene.add(layer.with_tint(ROOT_DEFAULT_UNTEXTURED_MESH_TINT));

    assert_eq!(scene.meshes().len(), 1);
    assert_eq!(DEFAULT_COLORED_MESH_TINT, [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn scene_memory_estimate_includes_each_layers_mesh_texture_and_overlay() {
    let first_mesh = textured_tri();
    let first_mesh_bytes = first_mesh.estimated_memory_bytes();
    let second_mesh = simple_triangle_mesh(None).expect("valid mesh");
    let second_mesh_bytes = second_mesh.estimated_memory_bytes();
    assert!(
        first_mesh_bytes >= second_mesh_bytes + 4,
        "the textured mesh accounts for its four RGBA bytes"
    );
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(first_mesh).with_overlay(
        OverlayKind::Paint,
        Some(Arc::new(vec![[255, 0, 0, 128]; 3])),
    ));
    scene.add(SceneMesh::new(second_mesh));

    assert!(
        scene.estimated_memory_bytes() >= first_mesh_bytes + second_mesh_bytes + 12,
        "textures, layer overlays, and every retained layer are included"
    );
}

#[test]
fn scene_memory_estimate_includes_render_residency_for_each_layer() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)),
        ],
        [0, 1, 2].repeat(64),
    )
    .expect("valid mesh");
    let mesh_bytes = mesh.estimated_memory_bytes();
    let renderer_bytes = mesh.estimated_gpu_memory_bytes(true);
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(mesh));

    assert!(
        scene.estimated_memory_bytes() >= mesh_bytes + renderer_bytes,
        "scene admission reserves GPU geometry and the wireframe buffer"
    );
}

#[test]
fn empty_scene_has_no_meshes() {
    let s = Scene::new();
    assert_eq!(s.meshes().len(), 0);
    assert_eq!(s.visible_count(), 0);
}

#[test]
fn add_two_meshes_for_upper_lower() {
    let mut s = Scene::new();
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([0.6, 0.8, 1.0, 1.0]),
    );
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.7, 0.6, 1.0]),
    );
    assert_eq!(s.meshes().len(), 2);
    assert_eq!(s.visible_count(), 2);
}

#[test]
fn insert_past_the_end_appends_and_returns_the_clamped_index() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let inserted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let inserted_id = inserted.id();

    assert_eq!(scene.insert(7, inserted), 1);
    assert_eq!(scene.meshes().len(), 2);
    assert_eq!(scene.meshes()[1].id(), inserted_id);
}

#[test]
fn insert_at_an_existing_index_shifts_later_layers() {
    let mut scene = Scene::new();
    let first = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let first_id = first.id();
    let later = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let later_id = later.id();
    scene.add(first);
    scene.add(later);

    let inserted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let inserted_id = inserted.id();
    assert_eq!(scene.insert(1, inserted), 1);

    assert_eq!(scene.meshes()[0].id(), first_id);
    assert_eq!(scene.meshes()[1].id(), inserted_id);
    assert_eq!(scene.meshes()[2].id(), later_id);
}

#[test]
fn new_scene_mesh_uses_dental_stone_tint() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert_eq!(entry.tint, DEFAULT_UNTEXTURED_MESH_TINT);
}

#[test]
fn colored_scene_mesh_uses_neutral_tint() {
    let entry = SceneMesh::new(colored_tri());
    assert_eq!(entry.tint, DEFAULT_COLORED_MESH_TINT);
}

#[test]
fn textured_scene_mesh_uses_neutral_tint() {
    let entry = SceneMesh::new(textured_tri());
    assert_eq!(entry.tint, DEFAULT_COLORED_MESH_TINT);
}

#[test]
fn opacity_is_clamped() {
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).with_opacity(5.0);
    assert_eq!(e.opacity, 1.0);
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).with_opacity(-1.0);
    assert_eq!(e.opacity, 0.0);
}

#[test]
fn wireframe_overlay_defaults_off_and_can_be_enabled() {
    let e = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(!e.wireframe);
    let e = e.with_wireframe(true);
    assert!(e.wireframe);
}

#[test]
fn hide_affects_visible_count() {
    let mut s = Scene::new();
    let i = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.meshes_mut()[i].visible = false;
    assert_eq!(s.visible_count(), 1);
}

#[test]
fn scene_bbox_unions_visible_meshes() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0))),
    );
    let b = s.bbox();
    assert!(!b.is_empty());
    assert_eq!(b.min.x, 0.0);
    assert!((b.max.x - 11.0).abs() < 1e-5, "max.x = {}", b.max.x);
}

#[test]
fn scene_bbox_skips_hidden_meshes() {
    let mut s = Scene::new();
    let i = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::new(100.0, 0.0, 0.0))),
    );
    s.meshes_mut()[i].visible = false;
    let b = s.bbox();
    assert!(!b.is_empty());
    assert!(b.min.x >= 100.0, "min.x = {}", b.min.x);
}

#[test]
fn scene_bbox_empty_scene() {
    let s = Scene::new();
    assert!(s.bbox().is_empty());
}

#[test]
fn scene_bbox_covers_rotated_layer_corners() {
    let mut scene = Scene::new();
    scene.add(
        SceneMesh::new(quad_mesh(None).expect("valid square mesh"))
            .with_transform(Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    );

    let bbox = scene.bbox();

    assert!(
        (bbox.max.x - std::f32::consts::SQRT_2).abs() < 1e-5,
        "max.x = {}",
        bbox.max.x
    );
    assert!(
        (bbox.max.y - std::f32::consts::SQRT_2).abs() < 1e-5,
        "max.y = {}",
        bbox.max.y
    );
    assert!(
        (bbox.min.x + std::f32::consts::SQRT_2).abs() < 1e-5,
        "min.x = {}",
        bbox.min.x
    );
}

#[test]
fn pick_ray_hits_visible_triangle_surface() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected surface hit");
    assert!(
        (hit - Vec3::new(0.25, 0.25, 0.0)).length() < 1e-5,
        "hit={hit}"
    );
}

#[test]
fn pick_ray_returns_nearest_visible_hit() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected nearest hit");
    assert!((hit.z - 5.0).abs() < 1e-5, "hit={hit}");
}

#[test]
fn pick_ray_hit_reports_layer_identity_and_triangle_index() {
    let mut s = Scene::new();
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let layer_index = s.add(
        SceneMesh::new(two_triangle_mesh(None).expect("valid two-triangle mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );
    let layer_id = s.meshes()[layer_index].id();

    let hit = s.pick_ray_hit(Vec3::new(2.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected editable face hit");
    assert_eq!(hit.layer_index, layer_index);
    assert_eq!(hit.layer_id, layer_id);
    assert_eq!(hit.triangle_index, 1);
    assert!(
        (hit.point - Vec3::new(2.25, 0.25, 5.0)).length() < 1e-5,
        "hit={hit:?}"
    );
}

#[test]
fn pick_layer_ray_hit_ignores_nearer_non_target_layers() {
    let mut scene = Scene::new();
    let target_index = scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let target_id = scene.meshes()[target_index].id();
    scene.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_transform(Affine3A::from_translation(Vec3::Z * 5.0)),
    );

    let hit = scene.pick_layer_ray_hit(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z, target_id);

    let hit = hit.expect("expected a hit on the requested layer");
    assert_eq!(hit.layer_index, target_index);
    assert_eq!(hit.layer_id, target_id);
    assert!(hit.point.z.abs() < 1e-5, "hit={hit:?}");
}

#[test]
fn pick_layer_ray_hit_rejects_hidden_or_stale_targets() {
    let mut scene = Scene::new();
    let mut target = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    target.visible = false;
    let target_id = target.id();
    scene.add(target);
    let stale_id = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).id();

    let origin = Vec3::new(0.25, 0.25, 10.0);
    assert!(scene
        .pick_layer_ray_hit(origin, Vec3::NEG_Z, target_id)
        .is_none());
    assert!(scene
        .pick_layer_ray_hit(origin, Vec3::NEG_Z, stale_id)
        .is_none());
}

#[test]
fn pick_ray_ignores_hidden_meshes() {
    let mut s = Scene::new();
    let mut hidden = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_transform(Affine3A::from_translation(Vec3::Z * 5.0));
    hidden.visible = false;
    s.add(hidden);
    s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    let hit = s.pick_ray(Vec3::new(0.25, 0.25, 10.0), Vec3::NEG_Z);

    let hit = hit.expect("expected visible hit");
    assert!(hit.z.abs() < 1e-5, "hit={hit}");
}

#[test]
fn picking_rejects_non_finite_or_zero_length_rays() {
    let mut scene = Scene::new();
    let layer = scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let layer_id = scene.meshes()[layer].id();
    let origin = Vec3::new(0.25, 0.25, 10.0);

    for direction in [
        Vec3::ZERO,
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(f32::NAN, 0.0, -1.0),
    ] {
        assert!(
            scene.pick_ray_hit(origin, direction).is_none(),
            "direction={direction:?}"
        );
        assert!(
            scene
                .pick_layer_ray_hit(origin, direction, layer_id)
                .is_none(),
            "direction={direction:?}"
        );
    }

    let origin = Vec3::new(f32::NAN, 0.25, 10.0);
    assert!(scene.pick_ray_hit(origin, Vec3::NEG_Z).is_none());
    assert!(scene
        .pick_layer_ray_hit(origin, Vec3::NEG_Z, layer_id)
        .is_none());
}

#[test]
fn picking_ignores_point_cloud_layers() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let cloud = SceneMesh::new(Mesh::point_cloud(
        None,
        vec![Vertex::at(Vec3::new(0.25, 0.25, 5.0))],
    ));
    let cloud_id = cloud.id();
    scene.add(cloud);

    let origin = Vec3::new(0.25, 0.25, 10.0);
    let hit = scene
        .pick_ray_hit(origin, Vec3::NEG_Z)
        .expect("the triangle layer is pickable");
    assert_eq!(hit.layer_index, 0);
    assert!(scene
        .pick_layer_ray_hit(origin, Vec3::NEG_Z, cloud_id)
        .is_none());
}

#[test]
fn remove_drops_requested_entry() {
    let mut s = Scene::new();
    let first = s.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let second = s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.7, 0.6, 1.0]),
    );
    let remaining_id = s.meshes()[second].id();

    let removed = s.remove(first).expect("entry removed");

    assert_eq!(removed.tint, DEFAULT_UNTEXTURED_MESH_TINT);
    assert_eq!(s.meshes().len(), 1);
    assert_eq!(s.meshes()[0].tint, [1.0, 0.7, 0.6, 1.0]);
    assert_eq!(s.meshes()[0].id(), remaining_id);
    assert!(
        s.remove(second).is_none(),
        "index is now out of date after removal"
    );
}

#[test]
fn scene_mesh_ids_are_stable_across_clone_remove_and_append() {
    let mut first_scene = Scene::new();
    first_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    first_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let first_id = first_scene.meshes()[0].id();
    let second_id = first_scene.meshes()[1].id();

    assert_ne!(first_id, second_id);
    assert_eq!(first_scene.clone().meshes()[0].id(), first_id);

    let removed = first_scene.remove(0).expect("first layer removed");
    assert_eq!(removed.id(), first_id);
    assert_eq!(first_scene.meshes()[0].id(), second_id);

    let mut second_scene = Scene::new();
    second_scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    let appended_id = second_scene.meshes()[0].id();
    first_scene.append_scene(second_scene);

    assert_eq!(first_scene.meshes()[0].id(), second_id);
    assert_eq!(first_scene.meshes()[1].id(), appended_id);
    assert_ne!(first_scene.meshes()[0].id(), first_scene.meshes()[1].id());
}

#[test]
fn append_scene_keeps_existing_order_and_appends_new_entries() {
    let mut s = Scene::new();
    s.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 1.0, 1.0, 1.0]),
    );

    let mut other = Scene::new();
    other.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([0.82, 0.90, 1.0, 1.0]),
    );
    other.add(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
            .with_tint([1.0, 0.88, 0.78, 1.0]),
    );

    s.append_scene(other);

    assert_eq!(s.meshes().len(), 3);
    assert_eq!(s.meshes()[0].tint, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(s.meshes()[1].tint, [0.82, 0.90, 1.0, 1.0]);
    assert_eq!(s.meshes()[2].tint, [1.0, 0.88, 0.78, 1.0]);
}

#[test]
fn append_scene_preserves_existing_scene_settings() {
    let mut s = Scene::new();
    s.background = [0.1, 0.2, 0.3, 1.0];

    let mut other = Scene::new();
    other.background = [0.9, 0.8, 0.7, 1.0];
    other.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));

    s.append_scene(other);

    assert_eq!(s.background, [0.1, 0.2, 0.3, 1.0]);
}

#[test]
fn a_layer_carries_an_optional_deviation_overlay() {
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(
        entry.overlay_colors().is_none(),
        "a plain layer has no overlay"
    );

    let colors = Arc::new(vec![[1u8, 2, 3, 255]; 3]);
    let entry = entry.with_overlay(OverlayKind::Measured, Some(colors));
    assert_eq!(entry.overlay_colors().map(|colors| colors.len()), Some(3));
    assert_eq!(entry.overlay_kind(), Some(OverlayKind::Measured));
}

#[test]
fn an_overlay_remembers_whether_it_is_a_reading_or_paint() {
    let colors = Arc::new(vec![[1u8, 2, 3, 255]; 3]);
    let painted = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_overlay(OverlayKind::Paint, Some(colors));

    assert_eq!(painted.overlay_kind(), Some(OverlayKind::Paint));
    assert_eq!(
        SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh")).overlay_kind(),
        None,
        "a layer with no overlay has no meaning to report"
    );
}

#[test]
fn clearing_the_overlay_removes_the_colors_and_the_kind() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    assert!(entry.overlay_colors().is_none());

    entry.set_overlay(OverlayKind::Paint, Some(Arc::new(vec![[1, 2, 3, 255]; 3])));
    assert_eq!(entry.overlay_kind(), Some(OverlayKind::Paint));

    entry.set_overlay(OverlayKind::Measured, None);
    assert!(entry.overlay_colors().is_none());
    assert_eq!(entry.overlay_kind(), None);

    entry.set_overlay(OverlayKind::Paint, Some(Arc::new(vec![[4, 5, 6, 255]; 3])));
    entry.clear_overlay();
    assert!(entry.overlay_colors().is_none());
    assert_eq!(entry.overlay_kind(), None);
}

#[test]
fn replacing_the_geometry_drops_a_stale_deviation_overlay() {
    let colors = Arc::new(vec![[9u8, 9, 9, 255]; 3]);
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_overlay(OverlayKind::Measured, Some(colors));

    let rebuilt = entry.with_mesh(simple_triangle_mesh(None).expect("valid mesh"));
    assert_eq!(rebuilt.id(), entry.id(), "the replacement keeps the layer id");

    assert!(
        rebuilt.overlay_colors().is_none(),
        "an overlay indexed by the old vertices must not survive new geometry"
    );
    assert_eq!(rebuilt.overlay_kind(), None);
}

#[test]
fn cloning_a_scene_shares_layer_geometry() {
    let mut scene = Scene::new();
    let entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"));
    let mesh = Arc::clone(&entry.mesh);
    scene.add(entry);

    let cloned = scene.clone();

    assert!(
        Arc::ptr_eq(&mesh, &scene.meshes()[0].mesh),
        "the original entry must still hold the same geometry"
    );
    assert!(
        Arc::ptr_eq(&scene.meshes()[0].mesh, &cloned.meshes()[0].mesh),
        "a cloned scene must share the geometry, not copy it"
    );
    assert_eq!(Arc::strong_count(&mesh), 3, "one handle per owner");
}

#[test]
fn cloning_a_scene_copies_metadata_independently() {
    let mut scene = Scene::new();
    scene.add(SceneMesh::new(
        simple_triangle_mesh(None).expect("valid mesh"),
    ));
    scene.meshes_mut()[0].transform = Affine3A::from_translation(Vec3::new(4.0, 0.0, 0.0));

    let mut cloned = scene.clone();
    cloned.meshes_mut()[0].transform = Affine3A::IDENTITY;

    assert_ne!(
        scene.meshes()[0].transform,
        cloned.meshes()[0].transform,
        "editing the clone's pose must not move the original"
    );
    assert!(
        Arc::ptr_eq(&scene.meshes()[0].mesh, &cloned.meshes()[0].mesh),
        "and must not have copied the geometry to do it"
    );
}

#[test]
fn unit_confirmation_scales_the_placement_and_records_the_factor() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::ambiguous_gltf());

    assert!(entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.import_units().scale_to_mm, 1000.0);
    assert_eq!(
        entry.import_units().confidence,
        UnitConfidence::ConfirmedByOperator
    );
    let scaled = entry.transform.transform_point3(Vec3::X);
    assert!((scaled.x - 1000.0).abs() < 1e-3);
    assert_eq!(entry.import_bbox().max.x, 1.0);
    assert!(!entry.confirm_import_units(SourceUnit::Meters));
}

#[test]
fn unit_confirmation_refuses_a_non_finite_stored_scale() {
    let mut entry = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation {
            scale_to_mm: f32::NAN,
            ..UnitInterpretation::ambiguous_gltf()
        });
    let transform = entry.transform;

    assert!(!entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.transform, transform);
    assert_eq!(entry.import_units().confidence, UnitConfidence::Ambiguous);
}

#[test]
fn unit_confirmation_refuses_a_rescale_that_overflows_the_bounds() {
    let mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::new(f32::MAX, 0.0, 0.0)),
            Vertex::at(Vec3::X),
            Vertex::at(Vec3::Y),
        ],
        vec![0, 1, 2],
    )
    .expect("valid mesh");
    let mut entry = SceneMesh::new(mesh).with_import_units(UnitInterpretation::ambiguous_gltf());
    let transform = entry.transform;

    assert!(!entry.confirm_import_units(SourceUnit::Meters));
    assert_eq!(entry.transform, transform);
    assert_eq!(entry.import_units().confidence, UnitConfidence::Ambiguous);
}

#[test]
fn unit_confirmation_refuses_assumed_millimeters_and_a_unitless_request() {
    let mut assumed = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::assumed_millimeters());
    let transform = assumed.transform;
    assert!(!assumed.confirm_import_units(SourceUnit::Meters));
    assert_eq!(assumed.transform, transform);
    assert_eq!(
        assumed.import_units().confidence,
        UnitConfidence::AssumedMillimeters
    );

    let mut ambiguous = SceneMesh::new(simple_triangle_mesh(None).expect("valid mesh"))
        .with_import_units(UnitInterpretation::ambiguous_gltf());
    let transform = ambiguous.transform;
    assert!(!ambiguous.confirm_import_units(SourceUnit::Unitless));
    assert_eq!(ambiguous.transform, transform);
    assert_eq!(
        ambiguous.import_units().confidence,
        UnitConfidence::Ambiguous
    );
}
