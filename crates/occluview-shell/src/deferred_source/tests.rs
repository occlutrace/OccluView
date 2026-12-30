//! Tests for deferred stream and path activation, identity revocation, and retired references.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use super::DeferredSource;

#[test]
fn initialize_stream_stages_lazy_source_without_path_metadata() {
    let mut source = DeferredSource::<u8>::default();
    let retired = source.initialize_stream(7_u8);

    assert!(retired.is_none());
    assert!(source.has_pending_stream());
    assert!(source.path().is_none());
    assert!(source.extension().is_none());
}

#[test]
fn initialize_path_clears_pending_stream_and_sets_extension() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(7_u8).is_none());
    let retired = source.initialize_path(PathBuf::from("scan/model.obj"), Some("obj".to_string()));

    assert!(
        retired.is_some(),
        "the old pending stream is returned, not dropped"
    );
    assert!(!source.has_pending_stream());
    assert_eq!(source.path(), Some(Path::new("scan/model.obj")));
    assert_eq!(source.extension(), Some("obj"));
}

#[test]
fn pending_stream_is_consumed_only_by_explicit_lazy_load() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(11_u8).is_none());

    let (stream, extension, token) = source
        .take_pending_stream()
        .expect("the staged stream is available exactly once");
    assert_eq!(stream, 11_u8);
    assert_eq!(extension, None);
    assert!(source.is_current(token));
    assert!(!source.has_pending_stream());
    assert!(source.take_pending_stream().is_none());
}

#[test]
fn take_pending_stream_returns_owned_extension_and_keeps_metadata() {
    let mut source = DeferredSource::<u8> {
        pending_stream: Some(11_u8),
        extension: Some("obj".to_string()),
        ..Default::default()
    };

    let (stream, extension, _) = source.take_pending_stream().expect("staged stream");

    assert_eq!(stream, 11_u8);
    assert_eq!(extension.as_deref(), Some("obj"));
    assert_eq!(source.extension(), Some("obj"));
}

#[test]
fn path_metadata_survives_a_non_stream_take() {
    let mut source = DeferredSource::<u8>::default();
    assert!(
        source
            .initialize_path(PathBuf::from("scan/model.obj"), Some("obj".to_string()))
            .is_none()
    );

    assert!(source.take_pending_stream().is_none());

    assert_eq!(source.path(), Some(Path::new("scan/model.obj")));
    assert_eq!(source.extension(), Some("obj"));
}

#[test]
fn clear_all_returns_any_pending_stream_and_revokes_identity() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(7_u8).is_none());
    let token = source.token();
    let retired = source.clear_all();

    assert_eq!(retired, Some(7_u8));
    assert!(!source.has_pending_stream());
    assert!(source.path().is_none());
    assert!(source.extension().is_none());
    assert!(!source.is_current(token));
}

#[test]
fn a_new_stream_activation_revokes_an_older_result_token() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(1_u8).is_none());
    let old_token = source.token();
    let (old_stream, _, _) = source.take_pending_stream().expect("staged stream");
    assert_eq!(old_stream, 1_u8);

    assert!(source.initialize_stream(2_u8).is_none());
    let new_token = source.token();

    assert_ne!(old_token, new_token);
    assert!(!source.is_current(old_token));
    assert!(source.is_current(new_token));
    assert_eq!(
        source.take_pending_stream().map(|(stream, _, _)| stream),
        Some(2_u8)
    );
}

#[test]
fn unload_revokes_a_taken_stream_result_token() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(3_u8).is_none());
    let token = source.token();
    let (taken_stream, _, _) = source.take_pending_stream().expect("staged stream");
    assert_eq!(taken_stream, 3_u8);

    let retired = source.clear_all();

    assert!(retired.is_none());
    assert!(!source.is_current(token));
    assert!(!source.has_pending_stream());
}

#[test]
fn path_and_stream_activations_do_not_share_identity() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(5_u8).is_none());
    let stream_token = source.token();
    let retired = source.initialize_path(PathBuf::from("scan/model.obj"), Some("obj".to_string()));

    assert!(retired.is_some());
    assert!(!source.is_current(stream_token));
    assert!(source.is_current(source.token()));
    assert!(source.path().is_some());
}

/// A stand-in `IStream` whose `Release` reenters the handler.
struct ReentrantStream {
    source: Weak<RefCell<DeferredSource<ReentrantStream>>>,
    reentered: Rc<Cell<bool>>,
}

impl Drop for ReentrantStream {
    fn drop(&mut self) {
        let Some(owner) = self.source.upgrade() else {
            return;
        };
        let retired = {
            let Ok(mut source) = owner.try_borrow_mut() else {
                return;
            };
            source.clear_all()
        };
        // Release the retired stream after the `clear_all` borrow ends.
        drop(retired);
        self.reentered.set(true);
    }
}

fn reentrant_source() -> (Rc<RefCell<DeferredSource<ReentrantStream>>>, Rc<Cell<bool>>) {
    (
        Rc::new(RefCell::new(DeferredSource::default())),
        Rc::new(Cell::new(false)),
    )
}

fn reentrant_stream(
    source: &Rc<RefCell<DeferredSource<ReentrantStream>>>,
    reentered: &Rc<Cell<bool>>,
) -> ReentrantStream {
    ReentrantStream {
        source: Rc::downgrade(source),
        reentered: Rc::clone(reentered),
    }
}

#[test]
fn replacing_a_pending_stream_returns_the_retired_reference_for_release() {
    let (source, reentered) = reentrant_source();
    let stream = reentrant_stream(&source, &reentered);
    assert!(source.borrow_mut().initialize_stream(stream).is_none());

    let replacement = reentrant_stream(&source, &reentered);
    let retired = source.borrow_mut().initialize_stream(replacement);
    assert!(retired.is_some());
    assert!(
        !reentered.get(),
        "the retired reference must not drop inside the RefCell borrow"
    );

    drop(retired);
    assert!(reentered.get());
}

#[test]
fn path_initialization_returns_the_retired_stream_reference_for_release() {
    let (source, reentered) = reentrant_source();
    let stream = reentrant_stream(&source, &reentered);
    assert!(source.borrow_mut().initialize_stream(stream).is_none());

    let retired = source
        .borrow_mut()
        .initialize_path(PathBuf::from("scan/model.obj"), Some("obj".to_string()));
    assert!(retired.is_some());
    assert!(!reentered.get());

    drop(retired);
    assert!(reentered.get());
}

#[test]
fn retired_stream_release_runs_after_the_handler_refcell_borrow_ends() {
    let (source, reentered) = reentrant_source();
    let stream = reentrant_stream(&source, &reentered);

    let retired = source.borrow_mut().initialize_stream(stream);
    assert!(retired.is_none());
    assert!(!reentered.get());

    let retired = source.borrow_mut().clear_all();
    assert!(retired.is_some());
    assert!(
        !reentered.get(),
        "Release must not run while the handler RefCell is borrowed"
    );

    drop(retired);
    assert!(
        reentered.get(),
        "Release reentered after the handler RefCell borrow ended"
    );
}

#[test]
fn a_stream_that_failed_to_load_is_staged_for_the_next_attempt() {
    let mut source = DeferredSource::<u8>::default();
    assert!(source.initialize_stream(7_u8).is_none());

    let (stream, _, token) = source.take_pending_stream().expect("staged stream");
    let (failed, released) =
        source.keep_unless_loaded::<(), &str>(stream, token, Err("no adapter"));
    assert_eq!(failed, Err("no adapter"));
    assert_eq!(released, None);
    let (stream, _, token) = source.take_pending_stream().expect("staged again");
    assert_eq!(stream, 7);

    let (loaded, released) = source.keep_unless_loaded::<(), &str>(stream, token, Ok(()));
    assert_eq!(loaded, Ok(()));
    assert_eq!(released, Some(7));
    assert!(source.take_pending_stream().is_none());
}

#[test]
fn a_consumed_stream_is_handed_back_for_release_outside_the_borrow() {
    let (source, reentered) = reentrant_source();
    let stream = reentrant_stream(&source, &reentered);
    assert!(source.borrow_mut().initialize_stream(stream).is_none());
    let (stream, _, token) = source
        .borrow_mut()
        .take_pending_stream()
        .expect("staged stream");

    let (loaded, released) =
        source
            .borrow_mut()
            .keep_unless_loaded::<(), &str>(stream, token, Ok(()));
    assert_eq!(loaded, Ok(()));
    assert!(!reentered.get(), "nothing is released under the borrow");
    drop(released);

    assert!(
        reentered.get(),
        "the consumed stream must be released after the handler RefCell borrow ends"
    );
}

#[test]
fn a_stale_restore_hands_the_stream_back_for_release_outside_the_borrow() {
    let (source, reentered) = reentrant_source();
    let stream = reentrant_stream(&source, &reentered);
    assert!(source.borrow_mut().initialize_stream(stream).is_none());
    let (stream, _, token) = source
        .borrow_mut()
        .take_pending_stream()
        .expect("staged stream");
    assert!(
        source
            .borrow_mut()
            .initialize_path(PathBuf::from("scan/model.obj"), Some("obj".to_string()))
            .is_none()
    );

    let released = source.borrow_mut().restore_pending_stream(stream, token);
    assert!(!reentered.get(), "nothing is released under the borrow");
    drop(released);

    assert!(
        reentered.get(),
        "a stale stream must be released after the handler RefCell borrow ends"
    );
}
