//! COM interfaces for `PreviewHandler`: lifecycle, window parenting, site,
//! `IInitializeWith*` sources and the class factory.

use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, HWND, RECT};
use windows::Win32::System::Com::{IClassFactory_Impl, IStream};
use windows::Win32::System::Ole::{IObjectWithSite_Impl, IOleWindow_Impl};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus as GetKeyboardFocus, SetFocus as SetKeyboardFocus,
};
use windows::Win32::UI::Shell::PropertiesSystem::{
    IInitializeWithFile_Impl, IInitializeWithStream_Impl,
};
use windows::Win32::UI::Shell::{
    IInitializeWithItem_Impl, IPreviewHandler, IPreviewHandler_Impl, IShellItem,
};
use windows::Win32::UI::WindowsAndMessaging::{MSG, SetParent};
use windows::core::{BOOL, Error, GUID, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref};

use super::{PreviewHandler, PreviewHandler_Impl};
use crate::com::{com_entry, e_fail, e_notimpl, e_pointer, lock_server, s_false};

impl IPreviewHandler_Impl for PreviewHandler_Impl {
    fn SetWindow(&self, hwnd: HWND, prc: *const RECT) -> windows::core::Result<()> {
        com_entry(
            "IPreviewHandler::SetWindow",
            || Err(e_fail()),
            || {
                if prc.is_null() {
                    return Err(e_pointer());
                }
                if hwnd.0.is_null() {
                    return Err(e_fail());
                }
                let previous_parent = self.this.parent_hwnd.get();
                let preview = self.this.preview_hwnd.get();
                if !preview.0.is_null() && previous_parent != hwnd {
                    // Previous parent handle is unused, SetParent errors propagate via `?`.
                    // SAFETY: `preview` is the live preview window.
                    let _ = unsafe { SetParent(preview, Some(hwnd))? };
                }
                self.this.parent_hwnd.set(hwnd);
                // SAFETY: `prc` is a caller-owned RECT valid for this call.
                *self.this.rect.borrow_mut() = unsafe { *prc };
                self.this.resize_preview_window()?;
                Ok(())
            },
        )
    }

    fn SetRect(&self, prc: *const RECT) -> windows::core::Result<()> {
        com_entry(
            "IPreviewHandler::SetRect",
            || Err(e_fail()),
            || {
                if prc.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: `prc` is a caller-owned RECT valid for this call.
                *self.this.rect.borrow_mut() = unsafe { *prc };
                self.this.resize_preview_window()?;
                Ok(())
            },
        )
    }

    fn DoPreview(&self) -> windows::core::Result<()> {
        com_entry(
            "IPreviewHandler::DoPreview",
            || Err(e_fail()),
            || {
                let owner = self.to_interface::<IPreviewHandler>();
                *self.this.owner.borrow_mut() = owner.downgrade()?;
                // Preview handle is unused, ensure_preview_window errors propagate via `?`.
                let _ = self.this.ensure_preview_window()?;
                self.this.render_preview_now()
            },
        )
    }

    fn Unload(&self) -> windows::core::Result<()> {
        com_entry(
            "IPreviewHandler::Unload",
            || Err(e_fail()),
            || {
                self.this.destroy_preview_window();
                self.this.clear_loaded_content();
                Ok(())
            },
        )
    }

    fn SetFocus(&self) -> windows::core::Result<()> {
        let target = {
            let preview = self.this.preview_hwnd.get();
            if preview.0.is_null() {
                self.this.parent_hwnd.get()
            } else {
                preview
            }
        };
        if target.0.is_null() {
            return Err(e_fail());
        }
        // Best-effort Win32 focus set, failure is ignored.
        // SAFETY: `target` is the preview child or host parent.
        let _ = unsafe { SetKeyboardFocus(Some(target)) };
        Ok(())
    }

    fn QueryFocus(&self) -> windows::core::Result<HWND> {
        // SAFETY: returns the window with focus for this thread.
        Ok(unsafe { GetKeyboardFocus() })
    }

    fn TranslateAccelerator(&self, _pmsg: *const MSG) -> windows::core::Result<()> {
        Err(s_false())
    }
}

impl IOleWindow_Impl for PreviewHandler_Impl {
    fn GetWindow(&self) -> windows::core::Result<HWND> {
        let preview = self.this.preview_hwnd.get();
        if preview.0.is_null() {
            Err(e_fail())
        } else {
            Ok(preview)
        }
    }

    fn ContextSensitiveHelp(&self, _fentermode: BOOL) -> windows::core::Result<()> {
        Err(e_notimpl())
    }
}

impl IObjectWithSite_Impl for PreviewHandler_Impl {
    fn SetSite(&self, punksite: Ref<'_, IUnknown>) -> windows::core::Result<()> {
        com_entry(
            "IObjectWithSite::SetSite",
            || Err(e_fail()),
            || {
                let generation = self.this.site_generation.get().wrapping_add(1);
                self.this.site_generation.set(generation);
                let site = punksite.as_ref().cloned().map(Rc::new);
                // AddRef may have installed a newer site through SetSite.
                if self.this.site_generation.get() != generation {
                    return Err(e_fail());
                }
                let retired = self.this.site.replace(site);
                // Drop the retired Rc after the borrow; its Release can reenter.
                drop(retired);
                Ok(())
            },
        )
    }

    fn GetSite(
        &self,
        riid: *const GUID,
        ppvsite: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        com_entry(
            "IObjectWithSite::GetSite",
            || Err(e_fail()),
            || {
                if ppvsite.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: ppvsite is a checked non-null out-parameter.
                unsafe { *ppvsite = std::ptr::null_mut() };
                if riid.is_null() {
                    return Err(e_pointer());
                }
                // End the borrow before calling the external site, which can reenter.
                let site = self.this.site.borrow().as_ref().map(Rc::clone);
                let Some(site) = site else {
                    return Err(e_fail());
                };
                // SAFETY: `riid`/`ppvsite` are COM-supplied.
                let hr = unsafe { site.query(riid, ppvsite) };
                if hr.is_ok() {
                    Ok(())
                } else {
                    Err(Error::from_hresult(hr))
                }
            },
        )
    }
}

impl IInitializeWithStream_Impl for PreviewHandler_Impl {
    fn Initialize(&self, pstream: Ref<'_, IStream>, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "preview IInitializeWithStream",
            || Err(e_fail()),
            || {
                let activation = self.this.source.borrow().token();
                let stream = pstream.ok()?.clone();
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                let retired = self.this.source.borrow_mut().initialize_stream(stream);
                self.this.preview_scene.borrow_mut().take();
                self.this.oversize_stream_len.set(None);
                self.this.clear_preview_bitmap();
                self.this.reset_drag();
                // Drop the retired reference after the borrow; Release can reenter.
                drop(retired);
                Ok(())
            },
        )
    }
}

impl IInitializeWithFile_Impl for PreviewHandler_Impl {
    fn Initialize(&self, pszfilepath: &PCWSTR, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "preview IInitializeWithFile",
            || Err(e_fail()),
            || {
                if pszfilepath.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: `pszfilepath` is a NUL-terminated wide string.
                let path = std::ffi::OsString::from_wide(unsafe { pszfilepath.as_wide() });
                self.this.initialize_path(PathBuf::from(path));
                Ok(())
            },
        )
    }
}

impl IInitializeWithItem_Impl for PreviewHandler_Impl {
    fn Initialize(&self, psi: Ref<'_, IShellItem>, _grfmode: u32) -> windows::core::Result<()> {
        com_entry(
            "preview IInitializeWithItem",
            || Err(e_fail()),
            || {
                let activation = self.this.source.borrow().token();
                let item = psi.ok()?;
                let path = crate::com::shell_item_path(item)?;
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                self.this.initialize_path(path);
                Ok(())
            },
        )
    }
}

impl IClassFactory_Impl for PreviewHandler_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        com_entry(
            "preview IClassFactory::CreateInstance",
            || Err(e_fail()),
            || {
                if ppvobject.is_null() {
                    return Err(e_pointer());
                }
                // SAFETY: ppvobject is a checked non-null out-param.
                unsafe { *ppvobject = std::ptr::null_mut() };
                if riid.is_null() {
                    return Err(e_pointer());
                }
                if !punkouter.is_null() {
                    return Err(Error::from_hresult(CLASS_E_NOAGGREGATION));
                }
                let provider = PreviewHandler::new();
                let unknown: IUnknown = provider.into();
                // SAFETY: `riid` and `ppvobject` are COM-supplied; `query` follows the ABI.
                let hr = unsafe { unknown.query(riid, ppvobject) };
                if hr.is_ok() {
                    Ok(())
                } else {
                    Err(Error::from_hresult(hr))
                }
            },
        )
    }

    fn LockServer(&self, flock: BOOL) -> windows::core::Result<()> {
        lock_server(flock.as_bool());
        Ok(())
    }
}
