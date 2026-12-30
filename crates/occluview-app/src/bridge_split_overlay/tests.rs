use super::*;

#[test]
fn plane_basis_is_finite_and_orthogonal_to_disc_normal() {
    for normal in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::new(1.0, 2.0, 3.0).normalize(),
    ] {
        let (u, v) = plane_basis(normal);
        assert!(u.is_finite() && v.is_finite());
        assert!(u.dot(normal).abs() < 1.0e-5);
        assert!(v.dot(normal).abs() < 1.0e-5);
        assert!(u.dot(v).abs() < 1.0e-5);
    }
}

fn english() -> crate::i18n::LocaleManager {
    crate::i18n::LocaleManager::for_tests()
}

#[test]
fn disc_miss_explains_how_to_correct_the_placement() {
    assert_eq!(
        error_label(
            &BridgeSplitToolError::Kernel(occluview_mesh_edit::BridgeSplitError::NoIntersection),
            &english(),
        ),
        "Disc misses the bridge. Move it into a connector."
    );
}

#[test]
fn topology_failures_do_not_expose_repair_instructions() {
    let label = error_label(
        &BridgeSplitToolError::Kernel(occluview_mesh_edit::BridgeSplitError::DegenerateInput {
            faces: 4,
        }),
        &english(),
    );
    assert!(!label.to_ascii_lowercase().contains("repair"));
    assert!(!label.to_ascii_lowercase().contains("degenerate"));
    assert!(label.contains("original mesh was kept"));
}

#[test]
fn panel_suffix_follows_the_active_catalog() {
    assert_eq!(millimetre_suffix(&english()), " mm");
    let mut russian = crate::i18n::LocaleManager::for_tests();
    russian.set_preference(crate::i18n::preference::UiLanguagePreference::Explicit(
        "ru",
    ));
    assert_eq!(millimetre_suffix(&russian), " мм");
}

#[test]
fn separator_disc_paints_behind_the_orthographic_eye() {
    let camera = Camera {
        distance: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        orthographic_height: 40.0,
        ..Camera::default()
    };
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
    let disc = SeparatorDisc {
        pose: DiscPose {
            center: Vec3::new(0.0, 0.0, 50.0),
            plane_normal: Vec3::Z,
            radius_mm: 4.0,
        },
        kerf_mm: 0.2,
        mode: BridgeSplitMode::Following,
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint_separator_disc(ui.painter(), &camera, rect, disc);
    });
    output.textures_delta.clear();
    assert!(
        !output.shapes.is_empty(),
        "a visible separator disc behind the orthographic eye must still paint"
    );
}
