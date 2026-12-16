#![no_main]
//! Update manifest JSON and minisign signature parser target.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    occluview_update::fuzz::manifest(data);
    let split = data.len() / 2;
    let (message, signature) = data.split_at(split);
    occluview_update::fuzz::signature(occluview_update::UPDATE_PUBKEYS, message, signature);
});
