#![no_main]
//! OBJ material directives and companion property parser target.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let split = data.len() / 2;
    let (obj, material) = data.split_at(split);
    occluview_formats::fuzz::companions(obj, material);
});
