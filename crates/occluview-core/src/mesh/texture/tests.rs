use super::*;

#[test]
fn mesh_texture_white_1x1() {
    let t = MeshTexture::white_1x1();
    assert_eq!(t.width(), 1);
    assert_eq!(t.height(), 1);
    assert_eq!(t.rgba(), vec![255, 255, 255, 255]);
}

#[test]
fn cloned_texture_shares_its_pixel_buffer() {
    let original = MeshTexture::new(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    let copy = original.clone();
    assert!(std::ptr::eq(original.rgba().as_ptr(), copy.rgba().as_ptr()));
}

#[test]
#[should_panic(expected = "buffer length does not match")]
fn a_texture_buffer_of_the_wrong_size_is_rejected() {
    drop(MeshTexture::new(2, 2, vec![0; 15]));
}

#[test]
#[should_panic(expected = "texture dimensions overflow RGBA8 byte length")]
fn a_texture_with_overflowing_dimensions_is_rejected() {
    drop(MeshTexture::new(1_u32 << 31, 1_u32 << 31, Vec::new()));
}
