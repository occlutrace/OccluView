#![no_main]
//! STL target. Layout detection and header checks gate the ASCII and binary parsing loops.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::stl::read(data);
});
