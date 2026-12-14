#![no_main]
//! GLB target. Its accessor and bufferView offset arithmetic sits behind the
//! glTF magic and a parseable JSON chunk, which a shared corpus rarely reaches.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::gltf::read(data);
});
