//! Cancelling a contact field after indexing has started stops the index build.

#![allow(
    clippy::float_cmp,
    clippy::expect_used,
    reason = "the test compares sentinel values exactly and joins its worker thread"
)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Mutex;
use std::thread;

use occluview_contact::{ContactField, ContactSettings, NO_CONTACT_MM, compute_contact_field};
use occluview_geometry::surface::CancelFlag;

use support::Mesh;

/// A grid-indexed corner array exceeds this while the contact field's own vertex arrays do not.
const LARGE_ALLOCATION_BYTES: usize = 1024 * 1024;

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

static CANCEL_SLOT: Mutex<Option<CancelFlag>> = Mutex::new(None);

struct CancelOnLargeAllocation;

impl CancelOnLargeAllocation {
    fn note(size: usize) {
        if size < LARGE_ALLOCATION_BYTES || !ARMED.try_with(Cell::get).unwrap_or(false) {
            return;
        }
        if let Ok(slot) = CANCEL_SLOT.try_lock()
            && let Some(cancel) = slot.as_ref()
        {
            cancel.cancel();
        }
    }
}

// SAFETY: every operation forwards to the system allocator with the same arguments.
unsafe impl GlobalAlloc for CancelOnLargeAllocation {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: `layout` is passed unchanged to the system allocator.
        let pointer = unsafe { System.alloc(layout) };
        Self::note(layout.size());
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `pointer` was allocated by `System` with this `layout`.
        unsafe { System.dealloc(pointer, layout) };
    }
}

#[global_allocator]
static ALLOCATOR: CancelOnLargeAllocation = CancelOnLargeAllocation;

fn measure_with_cancel_on_index_allocation(
    subject: Mesh,
    antagonist: Mesh,
) -> (ContactField, bool) {
    let cancel = CancelFlag::new();
    *CANCEL_SLOT.lock().expect("cancellation slot lock") = Some(cancel.clone());
    let worker_cancel = cancel.clone();
    let worker = thread::spawn(move || {
        ARMED.with(|armed| armed.set(true));
        let field = compute_contact_field(
            subject.soup(),
            antagonist.soup(),
            ContactSettings::default(),
            &worker_cancel,
        );
        ARMED.with(|armed| armed.set(false));
        field
    });
    let field = worker.join().expect("contact worker thread");
    *CANCEL_SLOT.lock().expect("cancellation slot lock") = None;
    (field, cancel.is_cancelled())
}

#[test]
fn cancelling_after_indexing_starts_stops_both_spatial_index_builds() {
    let small = || support::plate((0.2, 0.2, 4, 4, 0.0, false));
    let large_antagonist = || support::plate((2.0, 2.0, 100, 100, -0.1, false));
    let (first_index, first_cancelled) =
        measure_with_cancel_on_index_allocation(small(), large_antagonist());
    assert!(
        first_cancelled,
        "the antagonist index build must allocate a large corner array and cancel"
    );
    assert!(
        first_index.diagnostics.index_failed,
        "a cancel raised during the antagonist index build must abort that index"
    );
    assert_eq!(
        first_index.diagnostics.subject_measured, 0,
        "no subject vertex may be probed after the antagonist index was cancelled"
    );
    assert!(
        first_index
            .subject_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "the cancelled first build leaves no subject reading"
    );

    let large_subject = || support::plate((2.0, 2.0, 100, 100, 0.0, false));
    let (second_index, second_cancelled) =
        measure_with_cancel_on_index_allocation(large_subject(), small());
    assert!(
        second_cancelled,
        "the subject index build must allocate a large corner array and cancel"
    );
    assert!(
        second_index.diagnostics.subject_measured > 0,
        "the subject was probed against the built antagonist index before the cancel"
    );
    assert!(
        second_index.diagnostics.index_failed,
        "a cancel raised during the subject index build must abort that index"
    );
    assert_eq!(
        second_index.diagnostics.antagonist_measured, 0,
        "no antagonist vertex may be probed after the subject index was cancelled"
    );
    assert!(
        second_index
            .antagonist_signed_mm
            .iter()
            .all(|value| *value == NO_CONTACT_MM),
        "the cancelled second build leaves no antagonist reading"
    );
}
