#![no_main]
//! STL target. Both readers sit behind the header and triangle-count checks, so the ASCII and binary loops only see input that starts from a valid file.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::stl::read(data);
});
