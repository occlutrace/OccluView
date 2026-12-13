//! Win32 right-click menu for the preview pane; the model lives in `crate::preview_menu`.
//! A right-drag orbits, so the menu opens only on release without movement.

use super::window::window_owns_handler;
use super::PreviewHandler;
use crate::preview_menu::icons::PreviewMenuIcon;
use crate::preview_menu::{PreviewMenuCommand, PreviewMenuEntry, PREVIEW_MENU_LAYOUT};
use crate::preview_scene::PreviewSceneState;
use occluview_i18n::LocalizedCatalog;
use std::mem::size_of;
use std::path::PathBuf;
use windows::core::PWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, DeleteObject, GetSysColor, COLOR_MENUTEXT, HBITMAP, HGDIOBJ,
};

use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, InsertMenuItemW, SetMenuDefaultItem, TrackPopupMenuEx,
    MENUITEMINFOW, MENU_ITEM_STATE, MFS_CHECKED, MFT_SEPARATOR, MFT_STRING, MIIM_BITMAP,
    MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TPM_TOPALIGN,
};

const BASE_ICON_PX: u32 = 16;

impl PreviewHandler {
    /// Track the context menu at a client-space point and run the chosen command.
    #[allow(clippy::too_many_lines)]
    pub(super) fn show_context_menu(&self, hwnd: HWND, client_point: POINT) {
        let wireframe_on = self
            .preview_scene
            .borrow()
            .as_ref()
            .is_some_and(PreviewSceneState::is_wireframe);
        let has_scene = self.preview_scene.borrow().is_some();
        let can_open = self.source.borrow().path().is_some();
        if !has_scene && !can_open {
            return;
        }
        let icon_px = menu_icon_size_px(hwnd);
        let locale = LocalizedCatalog::for_system();

        // SAFETY: creates a fresh, unowned popup menu we destroy below.
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };

        // The menu references, not copies, these bitmaps; free them after the menu.
        let mut icons: Vec<HBITMAP> = Vec::new();
        let mut default_id: Option<u32> = None;
        for entry in PREVIEW_MENU_LAYOUT {
            match entry {
                PreviewMenuEntry::Separator => {
                    if default_id.is_none() || !has_scene {
                        continue;
                    }
                    let info = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: MIIM_FTYPE,
                        fType: MFT_SEPARATOR,
                        ..Default::default()
                    };
                    // SAFETY: `menu` is live and `info` is a valid separator descriptor.
                    let _ = unsafe { InsertMenuItemW(menu, u32::MAX, true, &info) };
                }
                PreviewMenuEntry::Command(command) => {
                    let command = *command;
                    // A stream attachment has no path the desktop application could open.
                    if (command == PreviewMenuCommand::Open && !can_open)
                        || (command != PreviewMenuCommand::Open && !has_scene)
                    {
                        continue;
                    }
                    if command.is_default() {
                        default_id = Some(command.id());
                    }
                    let bitmap = menu_icon_hbitmap(command.icon(), icon_px);
                    if !bitmap.0.is_null() {
                        icons.push(bitmap);
                    }

                    let label_text = locale
                        .text(command.label_key())
                        .unwrap_or_else(|| format!("⟦{}⟧", command.label_key()));
                    let mut label: Vec<u16> = label_text
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let mut mask = MIIM_ID | MIIM_STRING | MIIM_FTYPE | MIIM_BITMAP;
                    let mut state = MENU_ITEM_STATE::default();
                    if command.is_checkable() {
                        mask |= MIIM_STATE;
                        if wireframe_on {
                            state = MFS_CHECKED;
                        }
                    }
                    let info = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: mask,
                        fType: MFT_STRING,
                        fState: state,
                        wID: command.id(),
                        hbmpItem: bitmap,
                        dwTypeData: PWSTR(label.as_mut_ptr()),
                        cch: (label.len() - 1) as u32,
                        ..Default::default()
                    };
                    // SAFETY: `menu` is live; `info` and `label` outlive the call, which copies.
                    let _ = unsafe { InsertMenuItemW(menu, u32::MAX, true, &info) };
                }
            }
        }

        if let Some(id) = default_id {
            // SAFETY: sets the bold default item by command id.
            let _ = unsafe { SetMenuDefaultItem(menu, id, 0) };
        }

        let mut screen_point = client_point;
        // SAFETY: `hwnd` is our preview child window; `screen_point` is a valid out-param.
        let _ = unsafe { ClientToScreen(hwnd, &mut screen_point) };

        let flags =
            TPM_RETURNCMD.0 | TPM_NONOTIFY.0 | TPM_LEFTALIGN.0 | TPM_TOPALIGN.0 | TPM_RIGHTBUTTON.0;
        let selection =
            // SAFETY: modal tracking on our own menu; TPM_RETURNCMD returns the id in BOOL.
            unsafe { TrackPopupMenuEx(menu, flags, screen_point.x, screen_point.y, hwnd, None) };

        // SAFETY: destroy the menu, then the app-owned icon bitmaps it referenced.
        let _ = unsafe { DestroyMenu(menu) };
        for bitmap in icons {
            // SAFETY: each bitmap was created here; the menu is destroyed above.
            let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
        }

        // Unload can destroy the window during the modal pump; act only if it still
        // points at this handler.
        if !window_owns_handler(hwnd, std::ptr::from_ref(self)) {
            return;
        }

        // TPM_RETURNCMD packs the id into the BOOL; menu ids are positive, 0 means none.
        let selected_id = u32::try_from(selection.0).unwrap_or(0);
        if selected_id != 0 {
            if let Some(command) = PreviewMenuCommand::from_id(selected_id) {
                let _ = self.run_menu_command(hwnd, command);
            }
        }
    }

    pub(super) fn key_fit_view(&self, hwnd: HWND) {
        let _ = self.run_menu_command(hwnd, PreviewMenuCommand::FitView);
    }

    pub(super) fn key_toggle_wireframe(&self, hwnd: HWND) {
        let _ = self.run_menu_command(hwnd, PreviewMenuCommand::ToggleWireframe);
    }

    fn run_menu_command(
        &self,
        hwnd: HWND,
        command: PreviewMenuCommand,
    ) -> windows::core::Result<()> {
        match command {
            PreviewMenuCommand::Open => {
                self.launch_in_app(hwnd);
                Ok(())
            }
            PreviewMenuCommand::FitView => {
                self.mutate_scene_and_repaint(PreviewSceneState::fit_view)
            }
            PreviewMenuCommand::ToggleWireframe => self.mutate_scene_and_repaint(|scene| {
                let enabled = !scene.is_wireframe();
                scene.set_wireframe(enabled)
            }),
        }
    }

    fn mutate_scene_and_repaint(
        &self,
        change: impl FnOnce(&mut PreviewSceneState) -> bool,
    ) -> windows::core::Result<()> {
        self.ensure_preview_scene_loaded()
            .map_err(super::handler::shell_error_to_hresult)?;
        let changed = {
            let mut scene = self.preview_scene.borrow_mut();
            scene.as_mut().is_some_and(change)
        };
        if changed {
            self.render_preview_now()?;
        }
        Ok(())
    }

    fn launch_in_app(&self, hwnd: HWND) {
        let Some(path) = self.source.borrow().path().map(PathBuf::from) else {
            // Stream-only preview with no filesystem path: nothing to launch.
            return;
        };
        super::super::app_launch::launch_in_app(hwnd, &path);
    }
}

fn menu_icon_size_px(hwnd: HWND) -> u32 {
    // SAFETY: `hwnd` is our live preview window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let dpi = if dpi == 0 { 96 } else { dpi };
    ((BASE_ICON_PX * dpi) / 96).clamp(BASE_ICON_PX, 48)
}

/// Rasterise, tint and premultiply a glyph into a 32bpp top-down bitmap.
fn menu_icon_hbitmap(icon: PreviewMenuIcon, size_px: u32) -> HBITMAP {
    let mask = icon.rasterize(size_px);
    // SAFETY: a pure system-colour query with no resources involved.
    let color = unsafe { GetSysColor(COLOR_MENUTEXT) };
    let (cr, cg, cb) = (color & 0xFF, (color >> 8) & 0xFF, (color >> 16) & 0xFF);

    let pixel_count = (size_px * size_px) as usize;
    if mask.len() != pixel_count * 4 {
        return HBITMAP::default();
    }
    let mut bgra = vec![0u8; pixel_count * 4];
    for i in 0..pixel_count {
        let a = u32::from(mask[i * 4 + 3]);
        bgra[i * 4] = ((cb * a) / 255) as u8;
        bgra[i * 4 + 1] = ((cg * a) / 255) as u8;
        bgra[i * 4 + 2] = ((cr * a) / 255) as u8;
        bgra[i * 4 + 3] = a as u8;
    }
    create_premultiplied_dib(size_px, size_px, &bgra).unwrap_or_default()
}

fn create_premultiplied_dib(
    width: u32,
    height: u32,
    bgra: &[u8],
) -> windows::core::Result<HBITMAP> {
    super::super::dib::create_top_down_bgra_dib(width, height, bgra)
}
