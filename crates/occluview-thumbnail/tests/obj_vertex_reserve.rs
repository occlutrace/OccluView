//! The OBJ fast path must not reserve capacity from a count taken from the file.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use occluview_thumbnail::fast_thumb::try_read_fast_thumbnail_mesh;

/// Largest single allocation requested while the test runs.
static LARGEST_ALLOCATION: AtomicUsize = AtomicUsize::new(0);

struct RecordingAllocator;

// SAFETY: every method forwards to `System` with the same layout, and the
// counter only observes the requested size.
unsafe impl GlobalAlloc for RecordingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST_ALLOCATION.fetch_max(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller passes the layout contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: RecordingAllocator = RecordingAllocator;

#[test]
fn malformed_obj_vertex_lines_do_not_reserve_capacity_from_the_line_count() {
    let bytes = b"v\n".repeat(2_000_000);
    LARGEST_ALLOCATION.store(0, Ordering::Relaxed);

    assert!(try_read_fast_thumbnail_mesh(Some("obj"), &bytes).is_none());

    let largest = LARGEST_ALLOCATION.load(Ordering::Relaxed);
    assert!(
        largest < 32 * 1024 * 1024,
        "the reader allocated {largest} bytes from the line count"
    );
}
