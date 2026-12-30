//! Shared icon renderer for application controls.
//! Lucide SVGs are vendored under ISC with Feather-derived portions under MIT
//! (see assets/icons/LICENSE-LUCIDE.txt); custom glyphs use the same grid.

use std::collections::HashMap;

use egui;

macro_rules! app_icons {
    ($($(#[$meta:meta])* $variant:ident),* $(,)?) => {
        /// Icons used by application controls.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum AppIcon {
            $(
                $(#[$meta])*
                $variant,
            )*
        }

        /// Every icon, in declaration order.
        #[cfg(test)]
        const ALL: [AppIcon; 66] = [$(AppIcon::$variant),*];
    };
}

app_icons!(
    /// Open a file or folder.
    Open,
    /// Add or load a new file.
    Add,
    /// Open application settings.
    Settings,
    /// Close a panel, dialog or tool.
    Close,
    /// Confirm or accept the current action.
    Check,
    /// Expand a menu or section.
    ChevronDown,
    /// Warning severity indicator.
    Warn,
    /// Error severity indicator.
    Error,
    /// Open the project's GitHub page.
    Github,
    /// Language or locale selection.
    Globe,
    /// View third-party licenses.
    Licenses,
    /// Install an available update.
    InstallUpdate,
    /// Export the current scene or model.
    Export,
    /// Theme or color palette selection.
    Palette,
    /// Show scan colors.
    ScanColors,
    /// Hide scan colors.
    ScanColorsOff,
    /// Show surface texture.
    Texture,
    /// Hide surface texture.
    TextureOff,
    /// Enter mesh editing mode.
    EditMesh,
    /// Repair the selected mesh.
    Repair,
    /// Flip mesh surface normals.
    FlipNormals,
    /// Show occlusal contacts.
    Contacts,
    /// Split or bridge a mesh section.
    BridgeSplit,
    /// Toggle wireframe display.
    Wireframe,
    /// Remove the selected item.
    Trash,
    /// Show a layer or item.
    Eye,
    /// Hide a layer or item.
    EyeOff,
    /// Fit the scene to the viewport.
    FitView,
    /// Toggle a split viewport.
    SplitView,
    /// Measure distances with the ruler.
    Ruler,
    /// Measure model thickness.
    Thickness,
    /// Open alignment tools.
    Align,
    /// Free-angle ruler measurement mode.
    AngleFree,
    /// Right-angle ruler measurement mode.
    AngleRight,
    /// Draw a freehand lasso selection.
    Lasso,
    /// Select a whole object.
    Object,
    /// Select all visible faces.
    SelectAll,
    /// Clear the current selection.
    SelectNone,
    /// Invert the current selection.
    SelectInvert,
    /// Delete selected faces or items.
    Delete,
    /// Keep selected faces and crop the rest.
    Keep,
    /// Close open mesh holes.
    CloseHoles,
    /// Smooth mesh sculpt mode.
    Smooth,
    /// Sculpt add or remove mode.
    SculptAdd,
    /// Cut or remove selected faces.
    Cut,
    /// Separate a mesh component.
    Separate,
    /// Undo the last edit.
    Undo,
    /// Redo the last undone edit.
    Redo,
    /// Select faces on the visible surface.
    SurfaceMode,
    /// Select faces through the mesh.
    ThroughMode,
    /// Fit the alignment automatically.
    AlignFit,
    /// Refine an existing alignment.
    AlignRefine,
    /// Show a scalar heatmap.
    Heatmap,
    /// Paint an alignment exclusion mask.
    MaskBrush,
    /// Ball sculpt brush tip.
    TipBall,
    /// Knife sculpt brush tip.
    TipKnife,
    /// Cylinder sculpt brush tip.
    TipCylinder,
    /// Move a layer between scenes.
    MoveLayer,
    /// Constrain movement to the vertical axis.
    MoveVertical,
    /// Constrain movement to a plane.
    MovePlane,
    /// Match surfaces that face the same way.
    OrientSame,
    /// Match surfaces that face each other.
    OrientFacing,
    /// Match surfaces facing either way.
    OrientAny,
    /// Snap clicked points to a contour.
    Snap,
    /// Keyboard and mouse reference.
    Keyboard,
    /// About the application.
    Info,
);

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
            Self::Keyboard => lucide!("keyboard"),
            Self::Info => lucide!("info"),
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
            Self::AlignRefine | Self::Snap => lucide!("magnet"),
            Self::Heatmap => lucide!("thermometer"),
            Self::MaskBrush => lucide!("brush"),
            Self::MoveLayer => lucide!("move"),
            Self::MoveVertical => lucide!("move-vertical"),
            Self::MovePlane => lucide!("move-3d"),
            Self::OrientSame => lucide!("align-same"),
            Self::OrientFacing => lucide!("align-facing"),
            Self::OrientAny => lucide!("align-any"),
        }
    }
}

/// Number of RGBA channels per rasterized pixel.
const RGBA_CHANNELS: usize = 4;
/// Index of the alpha channel in a rasterized pixel.
const ALPHA_CHANNEL_INDEX: usize = 3;
/// Maximum value of an 8-bit channel scaled to 16 bits for math.
const CHANNEL_MAX: u16 = 255;
/// Minimum rasterized icon size in pixels.
const MIN_ICON_PX: usize = 8;
/// Maximum rasterized icon size in pixels.
const MAX_ICON_PX: usize = 256;

/// Rasterizes an icon to a straight-alpha RGBA image at px by px, inked in color.
/// Lucide strokes use `currentColor`, replaced before parsing.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Icon pixel sizes are clamped to small display dimensions."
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
    for p in rgba.as_chunks_mut::<RGBA_CHANNELS>().0 {
        let a = u16::from(p[ALPHA_CHANNEL_INDEX]);
        #[expect(
            clippy::manual_checked_ops,
            reason = "nonzero alpha guard precedes pixel division"
        )]
        if a > 0 {
            for c in &mut p[..ALPHA_CHANNEL_INDEX] {
                *c = ((u16::from(*c) * CHANNEL_MAX) / a) as u8;
            }
        }
        // Monochrome glyph: scale coverage alpha by the ink's alpha.
        p[ALPHA_CHANNEL_INDEX] = ((a * tint_alpha) / CHANNEL_MAX) as u8;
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
    clippy::cast_sign_loss,
    reason = "Icon pixel sizes are clamped to 8..=256."
)]
fn texture(
    ctx: &egui::Context,
    icon: AppIcon,
    logical_size: f32,
    color: egui::Color32,
) -> egui::TextureHandle {
    let ppi = ctx.pixels_per_point();
    let px = ((logical_size * ppi).round() as usize).clamp(MIN_ICON_PX, MAX_ICON_PX);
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
pub fn paint(painter: &egui::Painter, rect: egui::Rect, icon: AppIcon, color: egui::Color32) {
    let side = rect.width().min(rect.height());
    let tex = texture(painter.ctx(), icon, side, color);
    let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
    let target = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(side));
    painter.image(tex.id(), target, uv, egui::Color32::WHITE);
}

#[cfg(test)]
mod tests;
