use std::mem::size_of;
use std::ptr::addr_of;

use super::*;

#[test]
fn vertex_layout_has_uv_appended() {
    // Layout: position@0, normal@12, color@24, uv@28, 36 bytes.
    assert_eq!(size_of::<Vertex>(), 36);
    let sample = Vertex {
        position: [1.0, 2.0, 3.0],
        normal: [4.0, 5.0, 6.0],
        color: [7, 8, 9, 10],
        uv: [11.0, 12.0],
    };
    let base = addr_of!(sample) as usize;
    assert_eq!(addr_of!(sample.position) as usize - base, 0);
    assert_eq!(addr_of!(sample.normal) as usize - base, 12);
    assert_eq!(addr_of!(sample.color) as usize - base, 24);
    assert_eq!(addr_of!(sample.uv) as usize - base, 28);
}
