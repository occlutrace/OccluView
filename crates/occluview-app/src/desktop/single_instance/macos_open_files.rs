//! Finder document-open callbacks on winit's AppKit delegate, installed before
//! eframe creates the window because Finder delivers documents at launch.

use std::ffi::{CStr, c_char};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Once;

use objc2::ffi;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDelegateReply, NSApplicationWillFinishLaunchingNotification,
};
use objc2_foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSObject, NSObjectProtocol, NSString, NSURL,
};

static INSTALL: Once = Once::new();

static OBSERVER_REGISTRATION: Once = Once::new();

/// Both optional AppKit callbacks return void and accept two object arguments.
const OBJECT_PAIR_METHOD_ENCODING: &[u8] = b"v@:@@\0";

define_class!(
    // SAFETY: `NSObject` has no subclassing requirements; the observer has no fields.
    #[unsafe(super = NSObject)]
    #[name = "OccluViewLaunchObserver"]
    #[thread_kind = MainThreadOnly]
    struct LaunchObserver;

    // SAFETY: `NSObjectProtocol` has no safety requirements.
    unsafe impl NSObjectProtocol for LaunchObserver {}

    impl LaunchObserver {
        #[unsafe(method(occluviewWillFinishLaunching:))]
        fn will_finish_launching(&self, _notification: &NSNotification) {
            install();
        }
    }
);

/// Add `AppKit`'s optional URL and file-open callbacks to the live class.
fn install_open_selectors(class: &AnyClass) -> Result<(), &'static str> {
    let urls_selector = sel!(application:openURLs:);
    let files_selector = sel!(application:openFiles:);

    // Keep the pair together rather than replace another handler.
    if class.instance_method(urls_selector).is_some()
        || class.instance_method(files_selector).is_some()
    {
        return Err("the application delegate already owns a document-open selector");
    }

    // SAFETY: `application_open_urls` has the selector's object-pair ABI.
    let urls_imp = unsafe {
        std::mem::transmute::<
            unsafe extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>),
            Imp,
        >(application_open_urls)
    };
    // SAFETY: `application_open_files` has the same object-pair ABI.
    let files_imp = unsafe {
        std::mem::transmute::<
            unsafe extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSString>),
            Imp,
        >(application_open_files)
    };
    let class_ptr = std::ptr::from_ref(class).cast_mut();
    let encoding = OBJECT_PAIR_METHOD_ENCODING.as_ptr().cast::<c_char>();

    // SAFETY: the class is the live delegate and both implementations match the ABI.
    unsafe {
        if !ffi::class_addMethod(class_ptr, urls_selector, urls_imp, encoding).as_bool() {
            return Err("could not add application:openURLs:");
        }
        if !ffi::class_addMethod(class_ptr, files_selector, files_imp, encoding).as_bool() {
            return Err("could not add application:openFiles:");
        }
    }
    Ok(())
}

/// Run [`install`] when `NSApplication` posts its will-finish-launching
/// notification. Call before the event loop.
pub(super) fn install_when_launching() {
    OBSERVER_REGISTRATION.call_once(register_launch_observer);
}

fn register_launch_observer() {
    if MainThreadMarker::new().is_none() {
        tracing::warn!("launch observer must be registered on the main thread");
        return;
    }

    // SAFETY: `new` is inherited from NSObject and returns a retained instance.
    let observer: Retained<LaunchObserver> = unsafe { msg_send![LaunchObserver::class(), new] };
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the center does not retain selector observers; `mem::forget` keeps it alive.
    unsafe {
        center.addObserver_selector_name_object(
            observer.as_super().as_super(),
            sel!(occluviewWillFinishLaunching:),
            Some(NSApplicationWillFinishLaunchingNotification),
            None,
        );
    }
    std::mem::forget(observer);
}

/// Install the Finder document handlers once, on the main thread.
pub(super) fn install() {
    INSTALL.call_once(install_now);
}

fn install_now() {
    let Some(main_thread) = MainThreadMarker::new() else {
        tracing::warn!("Finder document handlers must be installed on the main thread");
        return;
    };
    let application = NSApplication::sharedApplication(main_thread);
    let Some(delegate) = application.delegate() else {
        tracing::warn!("winit has no NSApplication delegate; Finder document opening is disabled");
        return;
    };

    let delegate_object: &AnyObject = (&*delegate).as_ref();
    match install_open_selectors(delegate_object.class()) {
        Ok(()) => tracing::info!("installed Finder document-open callbacks on winit delegate"),
        Err(reason) => {
            tracing::warn!(reason, "Finder document-open callbacks were not installed");
        }
    }
}

/// Collect paths without lossy UTF-8. Returns `None` above the protocol path limit.
fn file_paths<T: Message>(
    items: &NSArray<T>,
    file_representation: impl Fn(&T) -> Option<NonNull<c_char>>,
) -> Option<Vec<PathBuf>> {
    let count = items.count() as usize;
    if count > super::protocol::MAX_REQUEST_PATHS {
        tracing::warn!(count, "Finder open request exceeds the path limit");
        return None;
    }

    let mut paths = Vec::with_capacity(count);
    for index in 0..count {
        let item = items.objectAtIndex(index as _);
        let Some(representation) = file_representation(&item) else {
            continue;
        };
        // SAFETY: Foundation returns a NUL-terminated path valid for the array item.
        let bytes = unsafe { CStr::from_ptr(representation.as_ptr()) }.to_bytes();
        if !bytes.is_empty() {
            paths.push(PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec())));
        }
    }
    Some(paths)
}

fn file_url_representation(url: &NSURL) -> Option<NonNull<c_char>> {
    url.isFileURL().then(|| url.fileSystemRepresentation())
}

fn path_representation(path: &NSString) -> Option<NonNull<c_char>> {
    Some(path.fileSystemRepresentation())
}

/// Queue the paths as a disk request; false when the list is empty or the write
/// fails.
fn queue_open_paths(paths: Vec<PathBuf>) -> bool {
    if paths.is_empty() {
        return false;
    }
    let request = super::OpenRequest {
        paths,
        activation_token: None,
    };
    match super::fallback::write_macos_open_request(&request) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(?error, "could not queue Finder document-open request");
            false
        }
    }
}

/// AppKit callback for `application:openURLs:`.
///
/// # Safety
/// AppKit calls it with live delegate, application and URL objects using the selector's
/// object-pair ABI.
unsafe extern "C-unwind" fn application_open_urls(
    _delegate: &AnyObject,
    _selector: Sel,
    _application: &NSApplication,
    urls: &NSArray<NSURL>,
) {
    let paths = file_paths(urls, file_url_representation);
    if !paths.is_some_and(queue_open_paths) {
        tracing::warn!("Finder URL event contained no queueable file paths");
    }
}

/// AppKit callback for `application:openFiles:`.
///
/// # Safety
/// AppKit calls it with live delegate, application and filename objects using the
/// selector's object-pair ABI.
unsafe extern "C-unwind" fn application_open_files(
    _delegate: &AnyObject,
    _selector: Sel,
    application: &NSApplication,
    filenames: &NSArray<NSString>,
) {
    let queued = file_paths(filenames, path_representation).is_some_and(queue_open_paths);
    let reply = if queued {
        NSApplicationDelegateReply::Success
    } else {
        NSApplicationDelegateReply::Failure
    };
    application.replyToOpenOrPrint(reply);
}

#[cfg(test)]
mod tests {
    use objc2::runtime::ClassBuilder;

    use super::*;

    #[test]
    fn finder_open_methods_keep_the_appkit_callback_encoding() {
        let builder = ClassBuilder::new(c"OccluViewFinderOpenTestDelegate", NSObject::class())
            .expect("the Finder callback test class name is unique");
        let class = builder.register();
        install_open_selectors(class).expect("both Finder callbacks install");

        for selector in [sel!(application:openURLs:), sel!(application:openFiles:)] {
            let method = class
                .instance_method(selector)
                .expect("the test delegate owns the Finder callback");
            assert_eq!(method.return_type().to_str().unwrap(), "v");
            for (index, expected) in ["@", ":", "@", "@"].into_iter().enumerate() {
                assert_eq!(
                    method.argument_type(index).unwrap().to_str().unwrap(),
                    expected
                );
            }
        }
    }

    #[test]
    fn existing_finder_open_selector_is_not_replaced() {
        let builder = ClassBuilder::new(c"OccluViewFinderOpenTakenTestDelegate", NSObject::class())
            .expect("the Finder callback taken test class name is unique");
        let class = builder.register();
        install_open_selectors(class).expect("the first Finder callback install succeeds");
        assert_eq!(
            install_open_selectors(class),
            Err("the application delegate already owns a document-open selector")
        );
    }
}
