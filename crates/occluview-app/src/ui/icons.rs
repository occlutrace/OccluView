//! Shared icon renderer for application controls.
//! Lucide SVGs are vendored under ISC with Feather-derived portions under MIT
//! (see assets/icons/LICENSE-LUCIDE.txt); custom glyphs use the same grid.

use std::collections::HashMap;

use eframe::egui;

/// Icons used by application controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AppIcon {
    Open,
    Add,
    Settings,
    Close,
    Check,
    ChevronDown,
    Warn,
    Error,
    Github,
    Globe,
    Licenses,
    InstallUpdate,
    Export,
    Palette,
    ScanColors,
    ScanColorsOff,
    Texture,
    TextureOff,
    EditMesh,
    Repair,
    FlipNormals,
    Contacts,
    BridgeSplit,
    Wireframe,
    Trash,
    Eye,
    EyeOff,
    FitView,
    SplitView,
    Ruler,
    Thickness,
    Align,
    AngleFree,
    AngleRight,
    Lasso,
    Object,
    SelectAll,
    SelectNone,
    SelectInvert,
    Delete,
    Keep,
    CloseHoles,
    Smooth,
    SculptAdd,
    Cut,
    Separate,
    Undo,
    Redo,
    SurfaceMode,
    ThroughMode,
    AlignFit,
    AlignRefine,
    Heatmap,
    MaskBrush,
    TipBall,
    TipKnife,
    TipCylinder,
    MoveLayer,
    MoveVertical,
    MovePlane,
}

impl AppIcon {
    /// SVG bytes for this icon, on the shared icon grid and stroke.
    fn svg(self) -> &'static [u8] {
        macro_rules! lucide {
            ($file:literal) => {
                include_bytes!(concat!("../../assets/icons/", $file, ".svg"))
            };
        }
        match self {
            Self::Open => lucide!("folder-open"),
            Self::Add => lucide!("file-plus-2"),
            Self::Settings => lucide!("settings"),
            Self::Close => lucide!("x"),
            Self::Check => lucide!("check"),
            Self::ChevronDown => lucide!("chevron-down"),
            Self::Warn => lucide!("triangle-alert"),
            Self::Error => lucide!("circle-alert"),
            Self::Github => lucide!("github"),
            Self::Globe => lucide!("globe"),
            Self::Licenses => lucide!("scroll-text"),
            Self::InstallUpdate => lucide!("hard-drive-download"),
            Self::Export => lucide!("upload"),
            Self::Palette => lucide!("palette"),
            Self::ScanColors => lucide!("droplet"),
            Self::ScanColorsOff => lucide!("droplet-off"),
            Self::Texture => lucide!("image"),
            Self::TextureOff => lucide!("image-off"),
            Self::EditMesh => lucide!("pencil"),
            Self::Repair => lucide!("wrench"),
            Self::FlipNormals => lucide!("refresh-ccw"),
            Self::Contacts => lucide!("circle-dot-dashed"),
            Self::TipBall => lucide!("sculpt-tip-ball"),
            Self::BridgeSplit => lucide!("unplug"),
            Self::Wireframe => lucide!("box"),
            Self::TipCylinder => lucide!("sculpt-tip-cylinder"),
            Self::Trash | Self::Delete => lucide!("trash-2"),
            Self::Eye => lucide!("eye"),
            Self::EyeOff => lucide!("eye-off"),
            Self::FitView => lucide!("maximize-2"),
            Self::SplitView => lucide!("split-view"),
            Self::Ruler => lucide!("ruler"),
            Self::Thickness => lucide!("proportions"),
            Self::Align => lucide!("combine"),
            Self::AngleFree => lucide!("angle-free"),
            Self::AngleRight => lucide!("angle-right"),
            Self::Lasso => lucide!("lasso"),
            Self::Object => lucide!("square-mouse-pointer"),
            Self::SelectAll => lucide!("square-check-big"),
            Self::SelectNone => lucide!("square-dashed"),
            Self::SelectInvert => lucide!("contrast"),
            Self::Keep => lucide!("crop"),
            Self::CloseHoles => lucide!("circle-dashed"),
            Self::Smooth => lucide!("waves"),
            Self::SculptAdd => lucide!("circle-plus"),
            Self::Cut => lucide!("scissors"),
            Self::TipKnife => lucide!("sculpt-tip-knife"),
            Self::Separate => lucide!("split"),
            Self::Undo => lucide!("undo-2"),
            Self::Redo => lucide!("redo-2"),
            Self::SurfaceMode => lucide!("layers"),
            Self::ThroughMode => lucide!("layers-3"),
            Self::AlignFit => lucide!("spline"),
            Self::AlignRefine => lucide!("magnet"),
            Self::Heatmap => lucide!("thermometer"),
            Self::MaskBrush => lucide!("brush"),
            Self::MoveLayer => lucide!("move"),
            Self::MoveVertical => lucide!("move-vertical"),
            Self::MovePlane => lucide!("move-3d"),
        }
    }
}

/// Rasterizes an icon to a straight-alpha RGBA image at px by px, inked in color.
/// Lucide strokes use `currentColor`, replaced before parsing.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn rasterize(icon: AppIcon, px: usize, color: egui::Color32) -> Option<egui::ColorImage> {
    let svg = std::str::from_utf8(icon.svg()).ok()?;
    let hex = format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b());
    let colored = svg.replace("currentColor", &hex);
    let tree = usvg_tree(&colored)?;
    let svg_size = tree.size();
    let scale = px as f32 / svg_size.width();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px as u32, px as u32)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia stores premultiplied alpha; egui wants straight alpha.
    let mut rgba = pixmap.data().to_vec();
    let tint_alpha = u16::from(color.a());
    for p in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(p[3]);
        #[expect(
            clippy::manual_checked_ops,
            reason = "nonzero alpha guard precedes pixel division"
        )]
        if a > 0 {
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * 255) / a) as u8;
            }
        }
        // Monochrome glyph: scale coverage alpha by the ink's alpha.
        p[3] = ((a * tint_alpha) / 255) as u8;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([px, px], &rgba))
}

fn usvg_tree(svg: &str) -> Option<resvg::usvg::Tree> {
    resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()
}

/// Cache key: icon, pixel size and full ink color including alpha.
type TextureCacheKey = (AppIcon, u32, egui::Color32);

#[derive(Clone, Default)]
struct TextureCache(HashMap<TextureCacheKey, egui::TextureHandle>);

const TEXTURE_CACHE_ID: &str = "occluview-icon-textures";

/// Cached texture for `icon` at `logical_size` points, rasterized at the display resolution.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn texture(
    ctx: &egui::Context,
    icon: AppIcon,
    logical_size: f32,
    color: egui::Color32,
) -> egui::TextureHandle {
    let ppi = ctx.pixels_per_point();
    let px = ((logical_size * ppi).round() as usize).clamp(8, 256);
    let key = (icon, px as u32, color);
    if let Some(texture) = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<TextureCache>(egui::Id::new(TEXTURE_CACHE_ID))
            .0
            .get(&key)
            .cloned()
    }) {
        return texture;
    }
    let image = rasterize(icon, px, color)
        .unwrap_or_else(|| egui::ColorImage::filled([px, px], egui::Color32::TRANSPARENT));
    // Two tints must not share a texture name.
    let name = format!(
        "icon/{icon:?}/{px}/{:02x}{:02x}{:02x}{:02x}",
        color.r(),
        color.g(),
        color.b(),
        color.a()
    );
    let tex = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<TextureCache>(egui::Id::new(TEXTURE_CACHE_ID))
            .0
            .insert(key, tex.clone());
    });
    tex
}

/// Draw `icon` centered in `rect`, sized to its smaller side.
pub(crate) fn paint(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: AppIcon,
    color: egui::Color32,
) {
    let side = rect.width().min(rect.height());
    let tex = texture(painter.ctx(), icon, side, color);
    let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
    let target = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(side));
    painter.image(tex.id(), target, uv, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon, in declaration order.
    const ALL: [AppIcon; 60] = [
        AppIcon::Open,
        AppIcon::Add,
        AppIcon::Settings,
        AppIcon::Close,
        AppIcon::Check,
        AppIcon::ChevronDown,
        AppIcon::Warn,
        AppIcon::Error,
        AppIcon::Github,
        AppIcon::Globe,
        AppIcon::Licenses,
        AppIcon::InstallUpdate,
        AppIcon::Export,
        AppIcon::Palette,
        AppIcon::ScanColors,
        AppIcon::ScanColorsOff,
        AppIcon::Texture,
        AppIcon::TextureOff,
        AppIcon::EditMesh,
        AppIcon::Repair,
        AppIcon::FlipNormals,
        AppIcon::Contacts,
        AppIcon::BridgeSplit,
        AppIcon::Wireframe,
        AppIcon::Trash,
        AppIcon::Eye,
        AppIcon::EyeOff,
        AppIcon::FitView,
        AppIcon::SplitView,
        AppIcon::Ruler,
        AppIcon::Thickness,
        AppIcon::Align,
        AppIcon::AngleFree,
        AppIcon::AngleRight,
        AppIcon::Lasso,
        AppIcon::Object,
        AppIcon::SelectAll,
        AppIcon::SelectNone,
        AppIcon::SelectInvert,
        AppIcon::Delete,
        AppIcon::Keep,
        AppIcon::CloseHoles,
        AppIcon::Smooth,
        AppIcon::SculptAdd,
        AppIcon::Cut,
        AppIcon::Separate,
        AppIcon::Undo,
        AppIcon::Redo,
        AppIcon::SurfaceMode,
        AppIcon::ThroughMode,
        AppIcon::AlignFit,
        AppIcon::AlignRefine,
        AppIcon::Heatmap,
        AppIcon::MaskBrush,
        AppIcon::TipBall,
        AppIcon::TipKnife,
        AppIcon::TipCylinder,
        AppIcon::MoveLayer,
        AppIcon::MoveVertical,
        AppIcon::MovePlane,
    ];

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
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint(
                ui.painter(),
                egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(24.0, 20.0)),
                AppIcon::Close,
                egui::Color32::BLACK,
            );
        });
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
                ((min_x + max_x) / 2.0 - 22.0).abs() <= 0.01,
                "glyph must stay centered horizontally"
            );
            assert!(
                ((min_y + max_y) / 2.0 - 30.0).abs() <= 0.01,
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
        assert!(first.id() == second.id(), "cache miss created a second texture");
        assert_eq!(
            ctx.tex_manager().read().num_allocated(),
            allocated,
            "cache hit must not allocate a texture"
        );
    }
}
