use super::*;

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
                let previous_parent = self.this.parent_hwnd.replace(hwnd);
                let preview = self.this.preview_hwnd.get();
                if !preview.0.is_null() && previous_parent != hwnd {
                    // SAFETY: `preview` is our live child preview window.
                    let _ = unsafe { SetParent(preview, Some(hwnd))? };
                }
                // SAFETY: `prc` is a caller-owned RECT pointer valid for this call.
                *self.this.rect.borrow_mut() = unsafe { *prc };
                // `MoveWindow` delivers `WM_SIZE` synchronously on a size
                // change, and that handler owns the re-render.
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
                // SAFETY: `prc` is a caller-owned RECT pointer valid for this call.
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
        // SAFETY: `target` is either our preview child or the host parent.
        let _ = unsafe { SetKeyboardFocus(Some(target)) };
        Ok(())
    }

    fn QueryFocus(&self) -> windows::core::Result<HWND> {
        // SAFETY: Win32 returns the HWND with focus for the current thread.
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
                // Take the incoming COM reference before the RefCell
                // replacement. Null clears the site.
                let generation = self.this.site_generation.get().wrapping_add(1);
                self.this.site_generation.set(generation);
                let site = punksite.as_ref().cloned().map(Rc::new);
                // AddRef may have installed a newer site through SetSite.
                if self.this.site_generation.get() != generation {
                    return Err(e_fail());
                }
                let retired = self.this.site.replace(site);
                // RefCell::replace released its internal borrow before
                // returning; drop the retired Rc outside the borrow because
                // its final Release can reenter GetSite/SetSite.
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
                if riid.is_null() || ppvsite.is_null() {
                    return Err(e_pointer());
                }
                // Snapshot the Rc and end the RefCell borrow before calling
                // the external site. The held Rc keeps the COM reference alive
                // if the custom QueryInterface reenters SetSite.
                let site = self.this.site.borrow().as_ref().map(Rc::clone);
                let Some(site) = site else {
                    return Err(e_fail());
                };
                // SAFETY: COM supplied `riid`/`ppvsite`.
                let hr = unsafe { site.query(riid, ppvsite) };
                if hr.is_ok() {
                    Ok(())
                } else {
                    Err(windows::core::Error::from_hresult(hr))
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
                // Acquire our owned reference before evaluating the
                // `borrow_mut()` receiver below. `Ref::ok` returns `&IStream`;
                // AddRef must not run while the handler RefCell is borrowed.
                let activation = self.this.source.borrow().token();
                let stream = pstream.ok()?.clone();
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                let retired = self
                    .this
                    .source
                    .borrow_mut()
                    .initialize_stream(stream);
                self.this.preview_scene.borrow_mut().take();
                self.this.oversize_stream_len.set(None);
                // Drop the retired COM reference only after the source borrow
                // is gone; its Release can reenter Initialize/Unload.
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
                // SAFETY: to_string() on a path with an unpaired surrogate
                // returns E_FAIL, which would deny a preview to a file Explorer
                // can otherwise open. Building a PathBuf from the wide string
                // keeps every code unit.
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
                // SAFETY: `GetDisplayName(SIGDN_FILESYSPATH)` returns a CoTaskMem
                // path.
                let path_ptr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
                // SAFETY: GetDisplayName returned a live NUL-terminated path.
                // Preserve every filename code unit before freeing its COM allocation.
                let path = std::ffi::OsString::from_wide(unsafe { path_ptr.as_wide() });
                // SAFETY: freeing the COM-owned pointer returned by GetDisplayName.
                unsafe { CoTaskMemFree(Some(path_ptr.as_ptr().cast())) };
                let still_current = self.this.source.borrow().is_current(activation);
                if !still_current {
                    return Err(e_fail());
                }
                self.this.initialize_path(PathBuf::from(path));
                Ok(())
            },
        )
    }
}
