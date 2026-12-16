#![no_main]
//! Fuzzes the product format surface plus the glTF reader that surface hides.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = occluview_formats::dispatch::dispatch_by_extension("stl", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("ply", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("obj", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("glb", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("gltf", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("off", data);
    let _ = occluview_formats::dispatch::dispatch_by_extension("3mf", data);
    let _ = occluview_formats::probe::probe(None, data);
    for ext in ["stl", "ply", "obj", "glb", "gltf", "off", "3mf", "xyz"] {
        let _ = occluview_formats::probe::probe(Some(ext), data);
    }
});
