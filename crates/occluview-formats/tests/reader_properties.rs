//! Contract every format must keep: a parsed mesh has in-range indices and finite
//! attributes, a second read of the same bytes yields the same positions, normals
//! and indices, mutated input either errors or yields a consistent mesh without a
//! panic or a hang, and writer output parses back to the same geometry.

#![allow(
    clippy::expect_used,
    clippy::float_cmp,
    reason = "reader property tests compare exact fixture values and geometry"
)]

use proptest::prelude::*;

use occluview_formats::dispatch::dispatch_by_extension;

mod support;

mod non_finite_positions {
    use super::dispatch_by_extension;

    fn reject(extension: &str, bytes: &[u8]) {
        let error = dispatch_by_extension(extension, bytes)
            .expect_err("a non-finite position must be refused");
        assert!(
            matches!(&error, occluview_formats::FormatError::Malformed { .. }),
            "a non-finite {extension} coordinate must be malformed, got {error:?}"
        );
        assert!(
            error.to_string().contains("not finite"),
            "the refusal must name the non-finite coordinate: {error}"
        );
    }

    #[test]
    fn ascii_stl() {
        reject("stl", b"solid scan\nfacet normal 0 0 1\nouter loop\nvertex NaN 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid scan\n");
    }

    #[test]
    fn binary_stl() {
        reject(
            "stl",
            &occluview_core::test_support::binary_stl(&[[
                0.0,
                0.0,
                1.0,
                f32::NAN,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
            ]]),
        );
    }

    #[test]
    fn obj() {
        reject("obj", b"v NaN 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    }

    #[test]
    fn ascii_off() {
        reject("off", b"OFF\n3 1 0\nNaN 0 0\n1 0 0\n0 1 0\n3 0 1 2\n");
    }

    #[test]
    fn binary_off() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut bytes = b"OFF BINARY\n".to_vec();
            for n in [3i32, 1, 0] {
                bytes.extend_from_slice(&n.to_be_bytes());
            }
            for f in [bad, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
                bytes.extend_from_slice(&f.to_be_bytes());
            }
            for n in [3i32, 0, 1, 2] {
                bytes.extend_from_slice(&n.to_be_bytes());
            }
            bytes.extend_from_slice(&0_i32.to_be_bytes());
            reject("off", &bytes);
        }
    }

    #[test]
    fn ascii_ply() {
        reject("ply", b"ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\nNaN 0 0\n");
    }

    #[test]
    fn binary_ply() {
        for big in [false, true] {
            let format = if big {
                "binary_big_endian"
            } else {
                "binary_little_endian"
            };
            let mut bytes = format!("ply\nformat {format} 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n").into_bytes();
            for f in [f32::NAN, 0.0, 0.0] {
                bytes.extend_from_slice(&if big {
                    f.to_be_bytes()
                } else {
                    f.to_le_bytes()
                });
            }
            reject("ply", &bytes);
        }
    }

    #[test]
    fn glb() {
        let (json, mut bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
        bin[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        reject("glb", &glb_bytes(json.to_vec(), &bin));
    }

    #[test]
    fn glb_transform_overflow() {
        let (json, mut bin) = occluview_core::test_support::minimal_triangle_glb_chunks();
        bin[..4].copy_from_slice(&f32::MAX.to_le_bytes());
        let mut doc: serde_json::Value = serde_json::from_slice(json).expect("JSON");
        doc["nodes"][0]["scale"] = serde_json::json!([2.0, 2.0, 2.0]);
        reject(
            "glb",
            &glb_bytes(serde_json::to_vec(&doc).expect("JSON"), &bin),
        );
    }

    fn glb_bytes(mut json: Vec<u8>, bin: &[u8]) -> Vec<u8> {
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut bytes = b"glTF".to_vec();
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(
            &u32::try_from(28 + json.len() + bin.len())
                .expect("length")
                .to_le_bytes(),
        );
        bytes.extend_from_slice(&u32::try_from(json.len()).expect("length").to_le_bytes());
        bytes.extend_from_slice(b"JSON");
        bytes.extend_from_slice(&json);
        bytes.extend_from_slice(&u32::try_from(bin.len()).expect("length").to_le_bytes());
        bytes.extend_from_slice(b"BIN\0");
        bytes.extend_from_slice(bin);
        bytes
    }
}

/// An OBJ with `vertices` positions and faces from `face_indices`, which may
/// point anywhere.
fn obj(vertices: &[f32], face_indices: &[u32]) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    for position in vertices.as_chunks::<3>().0 {
        let _ignored = writeln!(text, "v {} {} {}", position[0], position[1], position[2]);
    }
    for face in face_indices.as_chunks::<3>().0 {
        let _ignored = writeln!(text, "f {} {} {}", face[0], face[1], face[2]);
    }
    text
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_binary_stl_reads_into_a_mesh_that_indexes_only_its_own_vertices(
        coordinates in proptest::collection::vec(-1.0e3_f32..1.0e3, 12..=120),
    ) {
        let bytes = occluview_core::test_support::binary_stl(coordinates.as_chunks::<12>().0);
        let mesh = dispatch_by_extension("stl", &bytes).expect("a well-formed binary STL");

        let vertices = mesh.vertices().len();
        for index in mesh.indices() {
            prop_assert!(
                (*index as usize) < vertices,
                "index {index} against {vertices} vertices"
            );
        }
        prop_assert_eq!(mesh.indices().len() % 3, 0);
        for vertex in mesh.vertices() {
            let normal = vertex.normal;
            prop_assert!(
                normal.iter().all(|component| component.is_finite()),
                "a normal came back as {normal:?}"
            );
        }
    }

    #[test]
    fn an_obj_with_arbitrary_face_indices_is_refused_or_consistent(
        vertices in proptest::collection::vec(-1.0e3_f32..1.0e3, 3..=60),
        faces in proptest::collection::vec(1_u32..40, 3..=30),
    ) {
        let usable_vertices = vertices.len() / 3 * 3;
        let usable_faces = faces.len() / 3 * 3;
        let text = obj(&vertices[..usable_vertices], &faces[..usable_faces]);

        if let Ok(mesh) = dispatch_by_extension("obj", text.as_bytes()) {
            let count = mesh.vertices().len();
            for index in mesh.indices() {
                prop_assert!(
                    (*index as usize) < count,
                    "index {index} against {count} vertices"
                );
            }
            prop_assert_eq!(mesh.indices().len() % 3, 0);
        }
    }

    #[test]
    fn reading_the_same_bytes_twice_gives_the_same_mesh(
        coordinates in proptest::collection::vec(-1.0e3_f32..1.0e3, 12..=240),
    ) {
        let bytes = occluview_core::test_support::binary_stl(coordinates.as_chunks::<12>().0);
        let first = dispatch_by_extension("stl", &bytes).expect("a well-formed binary STL");
        let second = dispatch_by_extension("stl", &bytes).expect("a well-formed binary STL");

        prop_assert_eq!(first.vertices().len(), second.vertices().len());
        prop_assert_eq!(first.indices(), second.indices());
        for (a, b) in first.vertices().iter().zip(second.vertices()) {
            prop_assert_eq!(a.position, b.position);
            prop_assert_eq!(a.normal, b.normal);
        }
    }

    #[test]
    fn arbitrary_bytes_under_any_extension_are_answered_not_survived(
        extension_choice in 0_usize..5,
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
    ) {
        let extension = ["stl", "ply", "obj", "glb", "off"][extension_choice];
        drop(dispatch_by_extension(extension, &bytes));
    }
}

/// A UTF-8 BOM must not hide the signature from the probe or the reader.
mod byte_order_mark {
    const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];
    const PLY: &str = "ply\nformat ascii 1.0\nelement vertex 3\n\
        property float x\nproperty float y\nproperty float z\n\
        element face 1\nproperty list uchar int vertex_indices\n\
        end_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    const STL: &str = "solid bom\nfacet normal 0 0 1\nouter loop\n\
        vertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid bom\n";

    fn with_bom(text: &str) -> Vec<u8> {
        let mut bytes = BOM.to_vec();
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    #[test]
    fn a_bom_prefixed_ply_is_probed_and_read() {
        let bytes = with_bom(PLY);
        let kind = occluview_formats::probe::probe(Some("ply"), &bytes)
            .expect("the probe must see through the BOM");
        assert_eq!(kind, occluview_formats::probe::FormatKind::Ply);
        let mesh = occluview_formats::ply::read(&bytes).expect("the reader must too");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn a_bom_prefixed_ascii_stl_is_read_as_ascii_not_binary() {
        let bytes = with_bom(STL);
        let mesh = occluview_formats::stl::read(&bytes).expect("an ASCII STL with a BOM");
        assert_eq!(
            mesh.triangle_count(),
            1,
            "it must not fall into the binary reader"
        );
    }

    #[test]
    fn a_bom_prefixed_file_still_dispatches_by_extension_when_the_magic_is_silent() {
        let bytes = with_bom("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
        assert!(
            occluview_formats::probe::probe(None, &bytes).is_err(),
            "OBJ has no magic signature"
        );
        let mesh = occluview_formats::dispatch::dispatch_by_extension("obj", &bytes)
            .expect("a BOM-prefixed OBJ by extension");
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn a_bom_prefixed_binary_stl_is_dispatched_and_read() {
        let mut bytes = BOM.to_vec();
        bytes.extend_from_slice(&[0u8; 80]);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        let triangle = [
            0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0,
        ];
        occluview_core::test_support::append_binary_stl_triangle(&mut bytes, &triangle);
        let mesh = occluview_formats::dispatch::dispatch_by_extension("stl", &bytes)
            .expect("a BOM-prefixed binary STL");
        assert_eq!(mesh.triangle_count(), 1);
    }
}

/// A header with an enormous element count must still terminate.
#[test]
fn a_pathological_element_count_terminates_for_every_ply_variant() {
    let huge = "18446744073709551615";
    for bytes in [
        format!("ply\nformat ascii 1.0\nelement face {huge}\nend_header\n"),
        format!("ply\nformat binary_little_endian 1.0\nelement face {huge}\nend_header\n"),
        format!("ply\nformat binary_big_endian 1.0\nelement face {huge}\nend_header\n"),
        format!("ply\nformat ascii 1.0\nelement vertex {huge}\nend_header\n"),
        format!("ply\nformat binary_little_endian 1.0\nelement vertex {huge}\nend_header\n"),
        format!("ply\nformat binary_big_endian 1.0\nelement vertex {huge}\nend_header\n"),
        format!(
            "ply\nformat binary_little_endian 1.0\nelement edge {huge}\n\
             property float x\nend_header\n"
        ),
        format!(
            "ply\nformat binary_big_endian 1.0\nelement edge {huge}\n\
             property float x\nend_header\n"
        ),
        format!(
            "ply\nformat ascii 1.0\nelement edge {huge}\n\
             property float x\nend_header\n"
        ),
    ] {
        // Returning is the assertion; a spin shows up as a hang.
        drop(occluview_formats::ply::read(bytes.as_bytes()));
    }
}

mod seeded_round_trips {
    use occluview_core::MeshTexture;
    use occluview_formats::{MeshWriteFormat, MeshWriteOptions};

    use super::support::{EncodedSample, TestRng, encoded_samples, read, seeded_mesh};

    #[test]
    fn seeded_meshes_round_trip_through_every_writer_and_reader() {
        for seed in 1..=48 {
            let source = seeded_mesh(seed);
            for EncodedSample {
                extension,
                bytes,
                preserves_color_and_uv,
            } in encoded_samples(&source)
            {
                let restored = read(extension, &bytes).expect("read encoded mesh");
                assert_eq!(
                    restored.indices(),
                    source.indices(),
                    "{extension}, seed {seed}"
                );
                assert_eq!(restored.vertices().len(), source.vertices().len());
                for (a, b) in restored.vertices().iter().zip(source.vertices()) {
                    assert_eq!(a.position, b.position, "{extension}, seed {seed}");
                    assert!(
                        a.normal
                            .iter()
                            .zip(b.normal)
                            .all(|(a, b)| (*a - b).abs() <= 1e-6),
                        "{extension}, seed {seed}"
                    );
                    if preserves_color_and_uv {
                        assert_eq!(a.color, b.color, "{extension}, seed {seed}");
                        assert!(
                            a.uv.iter()
                                .zip(b.uv)
                                .all(|(a, b)| (*a - b).abs() <= 1.0 / 32767.0),
                            "{extension}, seed {seed}"
                        );
                    }
                }
                if extension == "glb" {
                    assert_eq!(restored.texture().expect("GLB texture").rgba(), [255; 4]);
                }
            }
        }
    }

    #[test]
    fn every_encoded_sample_reads_identically_twice() {
        for seed in 1..=16 {
            let source = seeded_mesh(seed);
            for EncodedSample {
                extension, bytes, ..
            } in encoded_samples(&source)
            {
                let first = read(extension, &bytes).expect("first read");
                let second = read(extension, &bytes).expect("second read");
                assert_eq!(first.vertices().len(), second.vertices().len());
                assert_eq!(
                    first.indices(),
                    second.indices(),
                    "{extension}, seed {seed}"
                );
                for (a, b) in first.vertices().iter().zip(second.vertices()) {
                    assert_eq!(a.position, b.position, "{extension}, seed {seed}");
                    assert_eq!(a.normal, b.normal, "{extension}, seed {seed}");
                    assert_eq!(a.color, b.color, "{extension}, seed {seed}");
                    assert_eq!(a.uv, b.uv, "{extension}, seed {seed}");
                }
            }
        }
    }

    #[test]
    fn seeded_textures_survive_obj_materials_and_glb() {
        use image::ImageEncoder as _;
        for seed in 1..=16 {
            let source = seeded_mesh(seed);
            let mut rng = TestRng::new(seed);
            let rgba: Vec<u8> = (0..4)
                .flat_map(|_| {
                    let color = rng.next_bytes();
                    [color[2], color[4], color[6], 255]
                })
                .collect();
            let mut png = Vec::new();
            image::codecs::png::PngEncoder::new(&mut png)
                .write_image(&rgba, 2, 2, image::ExtendedColorType::Rgba8)
                .expect("texture PNG");
            let directory = tempfile::tempdir().expect("texture directory");
            let obj_path = directory.path().join("scan.obj");
            let mut obj = Vec::from(b"mtllib scan.mtl\nusemtl scan\n".as_slice());
            occluview_formats::write_mesh(
                &mut obj,
                &source,
                MeshWriteFormat::Obj,
                MeshWriteOptions::default(),
            )
            .expect("OBJ export");
            std::fs::write(&obj_path, obj).expect("OBJ file");
            std::fs::write(
                directory.path().join("scan.mtl"),
                b"newmtl scan\nKd 1 1 1\nmap_Kd atlas.png\n",
            )
            .expect("MTL file");
            std::fs::write(directory.path().join("atlas.png"), png).expect("PNG file");
            let restored = occluview_formats::dispatch::read_file(&obj_path).expect("textured OBJ");
            assert_eq!(restored.texture().expect("OBJ atlas").rgba(), rgba);
            assert_eq!(restored.vertices().len(), source.vertices().len());
            for (actual, expected) in restored.vertices().iter().zip(source.vertices()) {
                assert_eq!(actual.position, expected.position);
                assert!(
                    actual
                        .uv
                        .iter()
                        .zip(expected.uv)
                        .all(|(a, b)| (*a - b).abs() <= 1e-6),
                    "UV changed across the OBJ vertical flip: {actual:?} vs {expected:?}"
                );
            }

            let mut textured = source.clone();
            textured.set_texture(MeshTexture::new(2, 2, rgba.clone()));
            let glb = occluview_formats::write_textured_glb(&textured).expect("textured GLB");
            assert_eq!(
                read("glb", &glb)
                    .expect("GLB")
                    .texture()
                    .expect("atlas")
                    .rgba(),
                rgba
            );
        }
    }

    #[test]
    fn seeded_file_mutations_return_errors_or_consistent_meshes() {
        for seed in 1..=8 {
            let source = seeded_mesh(seed);
            let mut rng = TestRng::new(seed);
            for EncodedSample {
                extension, bytes, ..
            } in encoded_samples(&source)
            {
                let mut mutations = Vec::new();
                let mut cuts = vec![
                    0,
                    1,
                    3,
                    4,
                    7,
                    11,
                    12,
                    27,
                    80,
                    83,
                    84,
                    bytes.len() / 2,
                    bytes.len() - 1,
                ];
                cuts.extend((0..bytes.len()).step_by(17));
                for cut in cuts.into_iter().filter(|cut| *cut < bytes.len()) {
                    mutations.push(bytes[..cut].to_vec());
                }
                for _ in 0..24 {
                    let mut changed = bytes.clone();
                    let random = rng.next_bytes();
                    let index =
                        usize::from(u16::from_le_bytes([random[3], random[4]])) % bytes.len();
                    changed[index] ^= 1 << (random[5] % 8);
                    mutations.push(changed);
                }
                if extension == "stl" && !bytes.starts_with(b"solid") {
                    let mut changed = bytes.clone();
                    changed[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
                    mutations.push(changed);
                }
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    for needle in ["element vertex ", "element face "] {
                        if let Some(start) = text.find(needle).map(|at| at + needle.len()) {
                            let count_len =
                                text[start..].bytes().take_while(u8::is_ascii_digit).count();
                            let mut changed = text.to_owned();
                            changed.replace_range(start..start + count_len, "18446744073709551615");
                            mutations.push(changed.into_bytes());
                        }
                    }
                }
                for changed in mutations {
                    let result = std::panic::catch_unwind(|| read(extension, &changed));
                    assert!(result.is_ok(), "panic reading {extension}, seed {seed}");
                    if let Ok(Ok(mesh)) = result {
                        assert!(mesh.indices().len().is_multiple_of(3));
                        assert!(mesh.indices().iter().all(|index| {
                            usize::try_from(*index).is_ok_and(|i| i < mesh.vertices().len())
                        }));
                        for vertex in mesh.vertices() {
                            assert!(
                                vertex
                                    .position
                                    .iter()
                                    .chain(&vertex.normal)
                                    .chain(&vertex.uv)
                                    .all(|v| v.is_finite())
                            );
                        }
                        assert!(mesh.vertices().len() <= changed.len().saturating_mul(3));
                    }
                }
            }
        }
    }
}
