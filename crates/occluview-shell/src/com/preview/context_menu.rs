//! Win32 right-click menu for the preview pane; the model lives in `crate::preview_menu`.

use std::mem::size_of;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    COLOR_MENUTEXT, ClientToScreen, DeleteObject, GetSysColor, HBITMAP, HGDIOBJ,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, HMENU, InsertMenuItemW, MENU_ITEM_STATE, MENUITEMINFOW,
    MFS_CHECKED, MFT_SEPARATOR, MFT_STRING, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STATE,
    MIIM_STRING, SetMenuDefaultItem, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TPM_TOPALIGN, TrackPopupMenuEx,
};
use windows::core::PWSTR;

use occluview_i18n::LocalizedCatalog;

use crate::com::dib::create_top_down_bgra_dib;
use crate::preview_menu::PreviewMenuIcon;
use crate::preview_menu::{PREVIEW_MENU_LAYOUT, PreviewMenuCommand, PreviewMenuEntry};
use crate::preview_scene::PreviewSceneState;

use super::PreviewHandler;
use super::window::window_owns_handler;

const BASE_ICON_PX: u32 = 16;

struct MenuEntryContext<'a> {
    wireframe_on: bool,
    has_scene: bool,
    can_open: bool,
    icon_px: u32,
    locale: &'a LocalizedCatalog,
}

struct PopupMenu {
    handle: HMENU,
    icons: Vec<HBITMAP>,
}

impl PopupMenu {
    fn create() -> Option<Self> {
        // SAFETY: fresh unowned popup menu, destroyed in `destroy`.
        let Ok(handle) = (unsafe { CreatePopupMenu() }) else {
            return None;
        };
        Some(Self {
            handle,
            icons: Vec::new(),
        })
    }

    fn insert_entry(
        &mut self,
        entry: PreviewMenuEntry,
        context: &MenuEntryContext<'_>,
        default_id: &mut Option<u32>,
    ) {
        match entry {
            PreviewMenuEntry::Separator => {
                if default_id.is_none() || !context.has_scene {
                    return;
                }
                let info = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE,
                    fType: MFT_SEPARATOR,
                    ..Default::default()
                };
                // Best-effort Win32 menu insert, a failed separator is ignored.
                // SAFETY: `handle` is live and `info` is a valid separator.
                let _ = unsafe { InsertMenuItemW(self.handle, u32::MAX, true, &info) };
            }
            PreviewMenuEntry::Command(command) => {
                if (command == PreviewMenuCommand::Open && !context.can_open)
                    || (command != PreviewMenuCommand::Open && !context.has_scene)
                {
                    return;
                }
                if command.is_default() {
                    *default_id = Some(command.id());
                }
                self.insert_command(command, context);
            }
        }
    }

    fn insert_command(&mut self, command: PreviewMenuCommand, context: &MenuEntryContext<'_>) {
        let bitmap = menu_icon_hbitmap(command.icon(), context.icon_px);
        if !bitmap.0.is_null() {
            self.icons.push(bitmap);
        }

        let label_text = context
            .locale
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
            if context.wireframe_on {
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
        // Best-effort Win32 menu insert, a failed item is ignored.
        // SAFETY: `handle` is live; `info` and `label` outlive the call, which copies.
        let _ = unsafe { InsertMenuItemW(self.handle, u32::MAX, true, &info) };
    }

    fn set_default(&self, id: u32) {
        // Best-effort Win32 default-item selection, failure is ignored.
        // SAFETY: sets the default item by command id.
        let _ = unsafe { SetMenuDefaultItem(self.handle, id, 0) };
    }

    fn destroy(self) {
        // Best-effort Win32 menu handle close.
        // SAFETY: destroy the menu, then the icon bitmaps it referenced.
        let _ = unsafe { DestroyMenu(self.handle) };
        for bitmap in self.icons {
            // Best-effort Win32 bitmap handle close.
            // SAFETY: each bitmap was created here; the menu is gone.
            let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
        }
    }
}

impl PreviewHandler {
    /// Show the modal context menu at `client_point`; a command runs only if `hwnd` still
    /// owns this handler.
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

        let Some(mut menu) = PopupMenu::create() else {
            return;
        };
        let context = MenuEntryContext {
            wireframe_on,
            has_scene,
            can_open,
            icon_px,
            locale: &locale,
        };
        let mut default_id: Option<u32> = None;
        for &entry in PREVIEW_MENU_LAYOUT {
            menu.insert_entry(entry, &context, &mut default_id);
        }

        if let Some(id) = default_id {
            menu.set_default(id);
        }

        let mut screen_point = client_point;
        // Best-effort Win32 coordinate conversion, failure falls back to client coordinates.
        // SAFETY: `hwnd` is the preview window; `screen_point` is a valid out-param.
        let _ = unsafe { ClientToScreen(hwnd, &mut screen_point) };

        let flags =
            TPM_RETURNCMD.0 | TPM_NONOTIFY.0 | TPM_LEFTALIGN.0 | TPM_TOPALIGN.0 | TPM_RIGHTBUTTON.0;
        let selection =
            // SAFETY: modal tracking; TPM_RETURNCMD returns the id in BOOL.
            unsafe {
                TrackPopupMenuEx(
                    menu.handle,
                    flags,
                    screen_point.x,
                    screen_point.y,
                    hwnd,
                    None,
                )
            };

        menu.destroy();

        if !window_owns_handler(hwnd, std::ptr::from_ref(self)) {
            return;
        }

        // TPM_RETURNCMD packs the id into BOOL; ids are positive, 0 means none.
        let selected_id = u32::try_from(selection.0).unwrap_or(0);
        if selected_id != 0 {
            if let Some(command) = PreviewMenuCommand::from_id(selected_id) {
                // Best-effort preview command, the context-menu path has no error channel.
                let _ = self.run_menu_command(hwnd, command);
            }
        }
    }

    pub(super) fn key_fit_view(&self, hwnd: HWND) {
        // Best-effort preview command, the keyboard shortcut has no error channel.
        let _ = self.run_menu_command(hwnd, PreviewMenuCommand::FitView);
    }

    pub(super) fn key_toggle_wireframe(&self, hwnd: HWND) {
        // Best-effort preview command, the keyboard shortcut has no error channel.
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
            PreviewMenuCommand::FitView => self.apply_scene_change(PreviewSceneState::fit_view),
            PreviewMenuCommand::ToggleWireframe => self.apply_scene_change(|scene| {
                let enabled = !scene.is_wireframe();
                scene.set_wireframe(enabled)
            }),
        }
    }

    fn launch_in_app(&self, hwnd: HWND) {
        let Some(path) = self.source.borrow().path().map(PathBuf::from) else {
            return;
        };
        crate::com::app_launch::launch_in_app(hwnd, &path);
    }
}

fn menu_icon_size_px(hwnd: HWND) -> u32 {
    // SAFETY: `hwnd` is the live preview window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let dpi = if dpi == 0 { 96 } else { dpi };
    ((BASE_ICON_PX * dpi) / 96).clamp(BASE_ICON_PX, 48)
}

fn menu_icon_hbitmap(icon: PreviewMenuIcon, size_px: u32) -> HBITMAP {
    let mask = icon.rasterize(size_px);
    // SAFETY: pure system-color query.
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
    create_top_down_bgra_dib(size_px, size_px, &bgra).unwrap_or_default()
}
