pub const APP_EXE_NAME: &str = "occluview.exe";

/// The shell's `IThumbnailProvider` category CLSID, not OccluView's own.
pub const THUMBNAIL_PROVIDER_CATEGORY: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

pub const PREVIEW_HANDLER_CATEGORY: &str = "{8895B1C6-B41F-4C1C-A562-0D564250836F}";

/// Extensions given a thumbnail provider and `ProgID`; `.gltf`/`.3mf` have no stream-safe reader.
pub const SUPPORTED_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;

pub const DEDICATED_FILE_ICON_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

pub const OFFERED_ONLY_EXTENSIONS: &[&str] = &[];

#[must_use]
pub fn owns_extension(extension: &str) -> bool {
    SUPPORTED_EXTENSIONS.contains(&extension) && !OFFERED_ONLY_EXTENSIONS.contains(&extension)
}
