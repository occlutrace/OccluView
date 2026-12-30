#[test]
fn binary_layout_matches_size_formula() {
    let mut bytes = occluview_core::test_support::binary_stl(&[[0.0; 12]; 3]);
    assert!(crate::stl::binary_layout_matches(&bytes));

    bytes.pop();
    assert!(!crate::stl::binary_layout_matches(&bytes));

    assert!(!crate::stl::binary_layout_matches(&[0u8; 10]));

    let mut bad = vec![0u8; 84];
    bad[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(!crate::stl::binary_layout_matches(&bad));
}

#[test]
fn bom_prefixed_stl_estimates_cover_the_whole_input() {
    let mut binary = vec![0xEF, 0xBB, 0xBF];
    binary.extend_from_slice(&occluview_core::test_support::binary_stl(&[]));
    let binary_estimate = super::estimate_peak_bytes(&binary).expect("binary estimate");
    assert!(
        binary_estimate >= binary.len() as u64,
        "binary estimate {binary_estimate} for {} bytes",
        binary.len()
    );

    let mut ascii = vec![0xEF, 0xBB, 0xBF];
    ascii.extend_from_slice(b"solid x\n");
    let ascii_estimate = super::estimate_peak_bytes(&ascii).expect("ASCII estimate");
    assert!(
        ascii_estimate >= ascii.len() as u64,
        "ASCII estimate {ascii_estimate} for {} bytes",
        ascii.len()
    );
}

#[test]
fn bom_binary_stl_with_overstated_count_reads_complete_records() {
    let mut bytes = vec![0xEF_u8, 0xBB, 0xBF];
    bytes.extend_from_slice(&[0_u8; 80]);
    bytes.extend_from_slice(&5_u32.to_le_bytes());
    let triangle: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    occluview_core::test_support::append_binary_stl_triangle(&mut bytes, &triangle);

    let mesh = crate::stl::read(&bytes)
        .expect("a BOM is ignored and an overstated count keeps its complete records");
    assert_eq!(mesh.triangle_count(), 1);
}
