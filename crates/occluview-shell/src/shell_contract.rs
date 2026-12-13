/// The installed GUI binary name used by shell "Open with" registration.
pub const APP_EXE_NAME: &str = "occluview.exe";

/// The shell's `IThumbnailProvider` category CLSID. This identifies the handler
/// type, not OccluView's own CLSID.
pub const THUMBNAIL_PROVIDER_CATEGORY: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

/// The shell preview handler category used by Explorer's Preview Pane.
pub const PREVIEW_HANDLER_CATEGORY: &str = "{8895B1C6-B41F-4C1C-A562-0D564250836F}";

/// File extensions OccluView registers a thumbnail provider and Open-with
/// `ProgID` for.
///
/// `.gltf` and `.3mf` are excluded because no stream-safe reader exists for
/// them.
pub const SUPPORTED_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;

/// Extensions whose installer entry names the shipped `occluview-3d.ico` icon.
///
/// Kept separate from `SUPPORTED_EXTENSIONS` so the installer icon list can be
/// checked independently.
pub const DEDICATED_FILE_ICON_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Supported extensions offered without claiming machine-wide ownership.
pub const OFFERED_ONLY_EXTENSIONS: &[&str] = &[];

/// Whether OccluView may write the machine-wide handler entries for `ext`.
#[must_use]
pub fn owns_extension(extension: &str) -> bool {
    SUPPORTED_EXTENSIONS.contains(&extension) && !OFFERED_ONLY_EXTENSIONS.contains(&extension)
}
