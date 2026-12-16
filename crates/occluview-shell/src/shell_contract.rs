//! Shared Windows shell registration contract for supported extensions and handler categories.
//! An extension is owned when supported and not offered-only.

/// Executable beside the shell DLL for Open with.
pub const APP_EXE_NAME: &str = "occluview.exe";

/// Shell `IThumbnailProvider` category CLSID.
pub const THUMBNAIL_PROVIDER_CATEGORY: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

/// Shell `IPreviewHandler` category CLSID.
pub const PREVIEW_HANDLER_CATEGORY: &str = "{8895B1C6-B41F-4C1C-A562-0D564250836F}";

/// Extensions offered for opening; owned ones also get thumbnail and preview handlers.
pub const SUPPORTED_EXTENSIONS: &[&str] = occluview_formats::V1_OPEN_EXTENSIONS;

/// Extensions with a dedicated file icon.
pub const DEDICATED_FILE_ICON_EXTENSIONS: &[&str] = &["stl", "ply", "obj", "glb", "off"];

/// Extensions offered for opening but not owned.
pub const OFFERED_ONLY_EXTENSIONS: &[&str] = &[];

/// Whether lowercase `extension`, without a dot, is supported and owned.
#[must_use]
pub fn owns_extension(extension: &str) -> bool {
    SUPPORTED_EXTENSIONS.contains(&extension) && !OFFERED_ONLY_EXTENSIONS.contains(&extension)
}

#[cfg(test)]
mod tests;
