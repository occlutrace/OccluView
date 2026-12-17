//! Selects light or dark preview pane colors from the Windows app theme setting.
//! A missing theme value defaults to light, with matching clear and canvas colors.

use windows::core::w;

const PREVIEW_LIGHT_BACKGROUND_SRGB: [f64; 4] = [0.80, 0.82, 0.84, 1.0];

const PREVIEW_DARK_BACKGROUND_SRGB: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

const PREVIEW_LIGHT_CANVAS_RGBA: [u8; 4] = [204, 209, 214, 255];

const PREVIEW_DARK_CANVAS_RGBA: [u8; 4] = [0, 0, 0, 255];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PreviewTheme {
    Light,
    Dark,
}

impl PreviewTheme {
    pub(super) const fn background_srgb(self) -> [f64; 4] {
        match self {
            Self::Light => PREVIEW_LIGHT_BACKGROUND_SRGB,
            Self::Dark => PREVIEW_DARK_BACKGROUND_SRGB,
        }
    }

    pub(super) const fn canvas_rgba(self) -> [u8; 4] {
        match self {
            Self::Light => PREVIEW_LIGHT_CANVAS_RGBA,
            Self::Dark => PREVIEW_DARK_CANVAS_RGBA,
        }
    }
}

pub(super) fn preview_theme() -> PreviewTheme {
    preview_theme_from_apps_use_light_theme(windows_apps_use_light_theme())
}

fn preview_theme_from_apps_use_light_theme(apps_use_light_theme: Option<bool>) -> PreviewTheme {
    match apps_use_light_theme {
        Some(false) => PreviewTheme::Dark,
        Some(true) | None => PreviewTheme::Light,
    }
}

fn windows_apps_use_light_theme() -> Option<bool> {
    crate::com::query_hkcu_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .map(|value| value != 0)
}

#[cfg(test)]
mod tests;
