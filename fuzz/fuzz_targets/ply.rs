#![no_main]
//! PLY target. The header gates the loops; seeds cover each format variant.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::ply::read(data);
});
