#![no_main]
//! PLY target. The property and face loops are reached only after a parseable header, so the seed corpus carries one valid header per format variant.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::ply::read(data);
});
