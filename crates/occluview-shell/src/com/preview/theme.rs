use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
    REG_DWORD, REG_VALUE_TYPE,
};

const ERROR_SUCCESS: u32 = 0;

const ERROR_FILE_NOT_FOUND: u32 = 2;

const PREVIEW_LIGHT_BACKGROUND_SRGB: [f64; 4] = [0.80, 0.82, 0.84, 1.0];

const PREVIEW_DARK_BACKGROUND_SRGB: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

const PREVIEW_LIGHT_CANVAS_RGBA: [u8; 4] = [204, 209, 214, 255];

const PREVIEW_DARK_CANVAS_RGBA: [u8; 4] = [0, 0, 0, 255];

/// Preview pane color scheme selected from the Windows personalization value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum PreviewTheme {
    Light,
    Dark,
}

impl PreviewTheme {
    /// Clear color as sRGB-encoded RGBA in 0..1.
    pub(super) const fn background_srgb(self) -> [f64; 4] {
        match self {
            Self::Light => PREVIEW_LIGHT_BACKGROUND_SRGB,
            Self::Dark => PREVIEW_DARK_BACKGROUND_SRGB,
        }
    }

    /// Pane canvas color as opaque RGBA bytes.
    pub(super) const fn canvas_rgba(self) -> [u8; 4] {
        match self {
            Self::Light => PREVIEW_LIGHT_CANVAS_RGBA,
            Self::Dark => PREVIEW_DARK_CANVAS_RGBA,
        }
    }
}

/// Pane theme from the Windows registry; missing or unreadable means `Light`.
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
    let mut hkey = HKEY::default();
    // SAFETY: `hkey` is a stack out-param and the literals are null-terminated.
    let open = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            None,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if open.0 != ERROR_SUCCESS {
        return None;
    }
    let value = query_registry_dword(hkey, w!("AppsUseLightTheme")).map(|value| value != 0);
    // SAFETY: `hkey` was opened successfully above.
    let _ = unsafe { RegCloseKey(hkey) };
    value
}

fn query_registry_dword(hkey: HKEY, value_name: PCWSTR) -> Option<u32> {
    let mut value_type = REG_VALUE_TYPE::default();
    let mut bytes = [0_u8; 4];
    let mut byte_len = bytes.len() as u32;
    // SAFETY: `bytes` is four bytes and `value_name` is a live null-terminated string.
    let query = unsafe {
        RegQueryValueExW(
            hkey,
            value_name,
            None,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if query.0 == ERROR_FILE_NOT_FOUND {
        return None;
    }
    if query.0 == ERROR_SUCCESS && value_type == REG_DWORD && byte_len >= 4 {
        Some(u32::from_le_bytes(bytes))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{preview_theme_from_apps_use_light_theme, PreviewTheme};

    #[test]
    fn a_missing_apps_use_light_theme_value_means_light() {
        assert_eq!(
            preview_theme_from_apps_use_light_theme(Some(true)),
            PreviewTheme::Light
        );
        assert_eq!(preview_theme_from_apps_use_light_theme(None), PreviewTheme::Light);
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
