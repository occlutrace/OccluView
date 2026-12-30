use super::*;

#[test]
fn companion_formats_reserve_compressed_and_decoded_image_memory() {
    let obj = b"v 0 0 0\nvt 0.5 0.5\n";
    let obj_peak = estimate_file_peak_bytes(FormatKind::Obj, obj, 0).expect("OBJ estimate");
    assert!(obj_peak < 1024 * 1024);
    assert!(
        estimate_companion_peak_bytes(true)
            >= crate::support::companions::MAX_COMPANION_IMAGE_BYTES.saturating_add(
                crate::support::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2)
            ),
        "an existing sidecar must be inside the import estimate"
    );
    let untextured_obj = estimate_file_peak_bytes(FormatKind::Obj, b"v 0 0 0\n", 0)
        .expect("untextured OBJ estimate");
    assert!(untextured_obj < 1024 * 1024);
    assert_eq!(estimate_companion_peak_bytes(false), 0);
}

#[test]
fn same_stem_ply_companions_do_not_require_a_texture_file_header() {
    let ply = b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
    assert!(!contains(ply, b"TextureFile"));
    assert!(crate::ply::may_have_uvs(ply));
    let reserve = crate::support::companions::MAX_COMPANION_IMAGE_BYTES
        .saturating_add(crate::support::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2));
    assert_eq!(estimate_companion_peak_bytes(true), reserve);
    assert_eq!(estimate_companion_peak_bytes(false), 0);
}

#[test]
fn embedded_texture_comment_case_does_not_change_the_ply_estimate() {
    let lower = b"ply\nformat ascii 1.0\ncomment occluviewtextureformat png\ncomment occluviewtexturebase64 QUJD\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
    let upper = b"ply\nformat ascii 1.0\ncomment OccluViewTextureFormat png\ncomment OccluViewTextureBase64 QUJD\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float s\nproperty float t\nend_header\n0 0 0 0 0\n";
    assert_eq!(
        estimate_file_peak_bytes(FormatKind::Ply, lower, 0).expect("lowercase estimate"),
        estimate_file_peak_bytes(FormatKind::Ply, upper, 0).expect("uppercase estimate"),
        "comment keys are case-insensitive, so both headers need the texture reserve"
    );
}

#[test]
fn escaped_json_texture_keys_still_reserve_texture_workspace() {
    fn glb_with_json(json: &[u8]) -> Vec<u8> {
        let padding = (4 - json.len() % 4) % 4;
        let json_length = json.len() + padding;
        let total = 12 + 8 + json_length;
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&u32::try_from(total).expect("length").to_le_bytes());
        glb.extend_from_slice(&u32::try_from(json_length).expect("length").to_le_bytes());
        glb.extend_from_slice(&crate::gltf::glb::JSON_CHUNK_TYPE.to_le_bytes());
        glb.extend_from_slice(json);
        glb.extend(std::iter::repeat_n(b' ', padding));
        glb
    }
    let plain = glb_with_json(br#"{"asset":{"version":"2.0"},"images":[],"textures":[]}"#);
    let escaped =
        glb_with_json(br#"{"asset":{"version":"2.0"},"\u0069mages":[],"text\u0075res":[]}"#);
    let reserve = crate::support::texture_decode::MAX_TEXTURE_RGBA_BYTES.saturating_mul(2);
    let plain_estimate =
        estimate_file_peak_bytes(FormatKind::Gltf, &plain, 0).expect("plain estimate");
    let escaped_estimate =
        estimate_file_peak_bytes(FormatKind::Gltf, &escaped, 0).expect("escaped estimate");
    assert!(plain_estimate >= reserve);
    assert!(
        escaped_estimate >= reserve,
        "escaped texture keys must reserve texture workspace: {escaped_estimate} < {reserve}"
    );
}

#[test]
fn off_estimate_covers_small_face_triangulation() {
    const CORNERS: usize = 64;
    let mut text = String::from("OFF\n4 1 0\n0 0 0\n1 0 0\n1 1 0\n0 1 0\n64");
    for index in 0..CORNERS {
        text.push(' ');
        text.push(char::from(b'0' + (index % 4) as u8));
    }
    text.push('\n');
    let bytes = text.into_bytes();

    let mesh = crate::off::read(&bytes).expect("the repeated fan polygon is read");
    assert_eq!(mesh.triangle_count(), CORNERS - 2);

    let estimate =
        estimate_file_peak_bytes(FormatKind::Off, &bytes, 0).expect("the crafted OFF fits");
    let corners = u64::try_from(CORNERS).expect("corner count fits");
    let buffers = corners * 4
        + corners * u64::try_from(size_of::<glam::Vec3>()).expect("Vec3 size fits")
        + (corners - 2) * u64::try_from(size_of::<[usize; 3]>()).expect("triangle size fits");
    let held_bytes = u64::try_from(bytes.len()).expect("length fits");
    assert!(
        estimate >= held_bytes + buffers,
        "estimate {estimate} does not cover the held file plus the face buffers \
         ({buffers} bytes)"
    );
}

#[test]
fn the_budget_is_half_of_memory_between_two_and_eight_gib() {
    const GIB: u64 = 1 << 30;
    assert_eq!(budget_for(None), 2 * GIB);
    assert_eq!(budget_for(Some(3 * GIB)), 2 * GIB);
    assert_eq!(budget_for(Some(10 * GIB)), 5 * GIB);
    assert_eq!(budget_for(Some(16 * GIB)), 8 * GIB);
    assert_eq!(budget_for(Some(64 * GIB)), 8 * GIB);
}

#[test]
fn the_total_is_read_from_meminfo() {
    let meminfo = "MemTotal:       16318172 kB\nMemFree:          100 kB\n";
    assert_eq!(meminfo_total_bytes(meminfo), Some(16_318_172 * 1024));
    assert_eq!(meminfo_total_bytes("MemFree: 100 kB\n"), None);
}

#[test]
fn a_refusal_names_the_computer_that_would_open_the_scene() {
    let size_for = |estimate| larger_size_for(estimate, Some(4 << 30));
    // Half of 95 % of the size sold, within 2 to 8 GiB: 1.9 (so 2), 3.8, 7.6 and 8 GiB.
    assert_eq!(size_for(2 << 30), Some(4));
    assert_eq!(size_for(3 << 30), Some(8));
    // The estimate of a 2.6 GB scan.
    assert_eq!(size_for(7_930_000_000), Some(16));
    assert_eq!(size_for(8 << 30), Some(32));
    assert_eq!(size_for((8 << 30) + 1), None);
}

#[test]
fn an_unknown_memory_size_names_no_computer() {
    assert_eq!(larger_size_for(3 << 30, None), None);
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[test]
fn this_computer_says_how_much_memory_it_has() {
    assert!(physical_memory_bytes().is_some_and(|total| total >= 1 << 30));
}
