#![no_main]
//! Embedded PNG and JPEG texture decoder target.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    occluview_formats::fuzz::texture(data);
});
