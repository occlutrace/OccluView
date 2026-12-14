/// Executable name expected beside the shell DLL for Open with.
pub const APP_EXE_NAME: &str = "occluview.exe";

/// The shell's `IThumbnailProvider` category CLSID, not OccluView's own.
pub const THUMBNAIL_PROVIDER_CATEGORY: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

/// The shell's `IPreviewHandler` category CLSID, not OccluView's own.
pub const PREVIEW_HANDLER_CATEGORY: &str = "{8895B1C6-B41F-4C1C-A562-0D564250836F}";

/// Extensions given a thumbnail provider and a `ProgID`: the formats in
/// `occluview_formats::V1_OPEN_EXTENSIONS`, all readable from a byte buffer.
/// `.gltf` JSON is not read and `.3mf` has no reader in this build.
pub const SUPPORTED_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;

/// Extensions with a dedicated file icon, without a leading dot.
pub const DEDICATED_FILE_ICON_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Extensions offered for opening but not registered as owned file types.
pub const OFFERED_ONLY_EXTENSIONS: &[&str] = &[];

/// Return whether `extension`, without a leading dot, is supported and owned by the shell.
#[must_use]
pub fn owns_extension(extension: &str) -> bool {
    SUPPORTED_EXTENSIONS.contains(&extension) && !OFFERED_ONLY_EXTENSIONS.contains(&extension)
}

#[cfg(test)]
mod tests;
