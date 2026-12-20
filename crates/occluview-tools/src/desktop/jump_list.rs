//! Windows Jump List publisher.
#![allow(
    unsafe_code,
    reason = "Shell COM and PROPVARIANT cleanup are unsafe by construction."
)]

use std::mem::ManuallyDrop;
use std::path::Path;

use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::Variant::VT_BSTR;
use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink,
};
use windows::core::{BSTR, HSTRING, Interface};

use crate::APP_USER_MODEL_ID;
use crate::desktop::jump_list_model::{JumpListItem, recent_scans_category};
use crate::desktop::paths::app_state_dir;
use crate::desktop::recent_files::RecentFiles;
use crate::i18n::LocaleManager;
use crate::i18n::os::SystemLocaleSource;

/// Replace the app's shell Jump List with `recent`'s entries in one
/// localized recent-scans category; an empty list deletes the Jump List. COM is
/// initialized for the calling thread for the duration of the call.
///
/// # Errors
/// Returns the first COM or Shell failure while publishing.
pub fn publish_recent_files(recent: &RecentFiles) -> windows::core::Result<()> {
    let items = recent.jump_list_items(recent.entries().len().max(1));
    let _apartment = ComApartment::init()?;

    // SAFETY: COM is initialized for this thread; the CLSID is the documented shell class.
    let destination_list: ICustomDestinationList =
        unsafe { CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER) }?;
    if items.is_empty() {
        // SAFETY: `destination_list` is live and the AppID string outlives the call.
        unsafe { destination_list.DeleteList(&HSTRING::from(APP_USER_MODEL_ID)) }?;
        return Ok(());
    }
    let category = localized_recent_scans_category();
    let exe_path = std::env::current_exe().map_err(|error| {
        windows::core::Error::new(
            windows::Win32::Foundation::E_FAIL,
            format!("could not determine the OccluView executable path: {error}"),
        )
    })?;
    // SAFETY: `destination_list` is live and the AppID string outlives the call.
    unsafe { destination_list.SetAppID(&HSTRING::from(APP_USER_MODEL_ID)) }?;
    let mut min_slots = 0;
    // SAFETY: `min_slots` is a live out-parameter for the duration of the call.
    let _removed: IObjectArray = unsafe { destination_list.BeginList(&raw mut min_slots) }?;

    // SAFETY: COM is initialized for this thread; the CLSID is the documented shell class.
    let collection: IObjectCollection =
        unsafe { CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER) }?;
    for item in items {
        let link = shell_link_for_item(&exe_path, &item)?;
        // SAFETY: `collection` is live and `link` outlives the call, which copies it.
        unsafe { collection.AddObject(&link) }?;
    }

    let object_array: IObjectArray = collection.cast()?;
    // SAFETY: `destination_list` is live; the category and array outlive the call.
    unsafe { destination_list.AppendCategory(&HSTRING::from(category), &object_array) }?;
    // SAFETY: `destination_list` is live and the list was begun above.
    unsafe { destination_list.CommitList() }?;

    Ok(())
}

fn localized_recent_scans_category() -> String {
    let state_dir = app_state_dir();
    let (locale, _) = LocaleManager::startup(state_dir.as_deref(), &SystemLocaleSource);
    recent_scans_category(&locale)
}

fn shell_link_for_item(exe_path: &Path, item: &JumpListItem) -> windows::core::Result<IShellLinkW> {
    // SAFETY: COM is initialized by the caller; ShellLink is an in-process shell class.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
    let exe_path = hstring_from_path(exe_path);
    let arguments = HSTRING::from_wide(&item.arguments);
    // SAFETY: The HSTRING outlives the call, which copies it into the link.
    unsafe { link.SetPath(&exe_path) }?;
    // SAFETY: The HSTRING outlives the call, which copies it into the link.
    unsafe { link.SetArguments(&arguments) }?;
    // SAFETY: The HSTRING outlives the call, which copies it into the link.
    unsafe { link.SetDescription(&HSTRING::from(&item.tooltip)) }?;
    // SAFETY: The HSTRING outlives the call, which copies it into the link.
    unsafe { link.SetIconLocation(&exe_path, 0) }?;

    let property_store: IPropertyStore = link.cast()?;
    let title = OwnedPropVariant::from_bstr(&item.title);
    // SAFETY: `title` owns the PROPVARIANT allocation until this function returns.
    unsafe { property_store.SetValue(&PKEY_Title, title.as_raw()) }?;
    // SAFETY: the title value was set on this store above.
    unsafe { property_store.Commit() }?;

    Ok(link)
}

fn hstring_from_path(path: &Path) -> HSTRING {
    use std::os::windows::ffi::OsStrExt;

    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    HSTRING::from_wide(&wide)
}

struct OwnedPropVariant(PROPVARIANT);

impl OwnedPropVariant {
    fn from_bstr(value: &str) -> Self {
        Self(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BSTR,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        bstrVal: ManuallyDrop::new(BSTR::from(value)),
                    },
                }),
            },
        })
    }

    fn as_raw(&self) -> &PROPVARIANT {
        &self.0
    }
}

impl Drop for OwnedPropVariant {
    fn drop(&mut self) {
        // Win32 cleanup return intentionally ignored in Drop.
        // SAFETY: this value was constructed with a BSTR in PROPVARIANT form.
        drop(unsafe { PropVariantClear(&raw mut self.0) });
    }
}

struct ComApartment;

impl ComApartment {
    fn init() -> windows::core::Result<Self> {
        // SAFETY: STA is requested for the current thread before using Shell COM.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: Paired with successful CoInitializeEx in ComApartment::init.
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod tests;
