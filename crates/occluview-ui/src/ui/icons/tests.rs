use super::*;

#[test]
fn every_icon_rasterizes_at_menu_and_cell_sizes() {
    for icon in ALL {
        for px in [15, 17, 18, 34] {
            let img = rasterize(icon, px, egui::Color32::from_rgb(26, 32, 44));
            assert!(img.is_some(), "{icon:?} failed to rasterize at {px}px");
            if let Some(img) = img {
                assert_eq!(img.width(), px);
                assert_eq!(img.height(), px);
            }
        }
    }
}

#[test]
fn recolor_changes_the_ink() {
    let dark = rasterize(AppIcon::Open, 24, egui::Color32::BLACK);
    let light = rasterize(AppIcon::Open, 24, egui::Color32::WHITE);
    assert!(dark.is_some() && light.is_some(), "rasterize failed");
    if let (Some(dark), Some(light)) = (dark, light) {
        let dark_alpha: u32 = dark.pixels.iter().map(|p| u32::from(p.a())).sum();
        let light_alpha: u32 = light.pixels.iter().map(|p| u32::from(p.a())).sum();
        assert_eq!(dark_alpha, light_alpha, "same coverage, different ink");
        assert!(dark_alpha > 0, "a folder glyph must actually paint pixels");
        assert!(
            dark.pixels.iter().zip(&light.pixels).any(|(d, l)| {
                d.a() > 0 && (d.r() != l.r() || d.g() != l.g() || d.b() != l.b())
            }),
            "ink color must reach the rendered pixels"
        );
    }
}

#[test]
fn non_square_icon_rect_keeps_the_glyph_square_and_centered() {
    use egui::epaint::Primitive;

    let ctx = egui::Context::default();
    let handle = texture(&ctx, AppIcon::Close, 20.0, egui::Color32::BLACK);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        paint(
            ui.painter(),
            egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(24.0, 20.0)),
            AppIcon::Close,
            egui::Color32::BLACK,
        );
    });
    output.textures_delta.clear();
    let mesh = ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .find_map(|clipped| match clipped.primitive {
            Primitive::Mesh(mesh) if mesh.texture_id == handle.id() => Some(mesh),
            _ => None,
        });
    assert!(mesh.is_some(), "paint must tessellate the icon texture");
    if let Some(mesh) = mesh {
        let min_x = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.x)
            .fold(f32::INFINITY, f32::min);
        let max_x = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.y)
            .fold(f32::INFINITY, f32::min);
        let max_y = mesh
            .vertices
            .iter()
            .map(|vertex| vertex.pos.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_x - min_x - 20.0).abs() <= 0.01,
            "glyph width must match the smaller side, got {}",
            max_x - min_x
        );
        assert!(
            (max_y - min_y - 20.0).abs() <= 0.01,
            "glyph height must match the smaller side, got {}",
            max_y - min_y
        );
        assert!(
            ((min_x.midpoint(max_x) - 22.0).abs() <= 0.01),
            "glyph must stay centered horizontally"
        );
        assert!(
            ((min_y.midpoint(max_y) - 30.0).abs() <= 0.01),
            "glyph must stay centered vertically"
        );
    }
}

#[test]
fn each_egui_context_owns_its_icon_texture() {
    let first = egui::Context::default();
    let second = egui::Context::default();
    let color = egui::Color32::from_rgb(37, 91, 143);

    let _first_texture = texture(&first, AppIcon::Globe, 19.0, color);
    let before = second.tex_manager().read().num_allocated();
    let _second_texture = texture(&second, AppIcon::Globe, 19.0, color);
    let after = second.tex_manager().read().num_allocated();

    assert_eq!(
        after,
        before + 1,
        "the second context must allocate its own texture"
    );
}

#[test]
fn texture_cache_reuses_the_handle_for_equal_inputs() {
    let ctx = egui::Context::default();
    let color = egui::Color32::from_rgb(37, 91, 143);
    let first = texture(&ctx, AppIcon::Globe, 19.0, color);
    let allocated = ctx.tex_manager().read().num_allocated();
    let second = texture(&ctx, AppIcon::Globe, 19.0, color);
    assert!(
        first.id() == second.id(),
        "cache miss created a second texture"
    );
    assert_eq!(
        ctx.tex_manager().read().num_allocated(),
        allocated,
        "cache hit must not allocate a texture"
    );
}
