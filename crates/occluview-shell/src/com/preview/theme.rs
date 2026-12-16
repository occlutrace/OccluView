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
mod tests {
    use super::{PreviewTheme, preview_theme_from_apps_use_light_theme};

    #[test]
    fn a_missing_apps_use_light_theme_value_means_light() {
        assert_eq!(
            preview_theme_from_apps_use_light_theme(Some(true)),
            PreviewTheme::Light
        );
        assert_eq!(
            preview_theme_from_apps_use_light_theme(None),
            PreviewTheme::Light
        );
        assert_eq!(
            preview_theme_from_apps_use_light_theme(Some(false)),
            PreviewTheme::Dark
        );
    }

    #[test]
    fn background_and_canvas_colors_describe_the_same_pane_color() {
        for theme in [PreviewTheme::Light, PreviewTheme::Dark] {
            let background = theme.background_srgb();
            let canvas = theme.canvas_rgba();
            assert_eq!(background[3], 1.0);
            assert_eq!(canvas[3], 255);
            for channel in 0..3 {
                let expected = (background[channel] * 255.0).round();
                assert!(
                    (f64::from(canvas[channel]) - expected).abs() <= 0.5,
                    "{theme:?} channel {channel} differs between the clear color and the canvas"
                );
            }
        }
    }
}
