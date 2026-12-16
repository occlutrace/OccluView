//! Shared fixtures and helpers for the formats integration tests.

use std::fmt::Write as _;

use occluview_core::{Mesh, MeshTexture, Vertex};
use occluview_formats::dispatch::dispatch_by_extension_shaded;
use occluview_formats::{
    FormatError, MeshShading, MeshWriteFormat, MeshWriteOptions, write_mesh, write_textured_glb,
};

pub(super) struct TestRng(u64);

impl TestRng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub(super) fn next_bytes(&mut self) -> [u8; 8] {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        self.0.to_le_bytes()
    }

    fn unit_fraction(&mut self) -> f32 {
        let bytes = self.next_bytes();
        f32::from(u16::from_le_bytes([bytes[4], bytes[5]]) & 0x7fff) / 32767.0
    }
}

pub(super) fn seeded_mesh(seed: u64) -> Mesh {
    let mut rng = TestRng::new(seed);
    let scale = [1e-8, 1.0, 1e6][usize::from(rng.next_bytes()[4] % 3)];
    let triangles = usize::from(rng.next_bytes()[4] % 4) + 1;
    let mut vertices = Vec::new();
    for _ in 0..triangles {
        let origin = glam::Vec3::new(
            rng.unit_fraction(),
            rng.unit_fraction(),
            rng.unit_fraction(),
        ) * scale;
        for offset in [glam::Vec3::ZERO, glam::Vec3::X, glam::Vec3::Y] {
            let color = rng.next_bytes();
            vertices.push(
                Vertex::at(origin + offset * scale)
                    .with_normal(glam::Vec3::Z)
                    .with_color([color[3], color[4], color[5], 255])
                    .with_uv([rng.unit_fraction(), rng.unit_fraction()]),
            );
        }
    }
    let indices = (0..u32::try_from(vertices.len()).expect("bounded vertices")).collect();
    Mesh::new_for_preview(None, vertices, indices).expect("valid triangle soup")
}

fn ply(mesh: &Mesh, binary: bool) -> Vec<u8> {
    let encoding = if binary { "binary_big_endian" } else { "ascii" };
    let mut bytes = format!(
        "ply\nformat {encoding} 1.0\ncomment TextureCoordinateOrigin top-left\nelement vertex {}\n\
             property float x\nproperty float y\nproperty float z\n\
             property float nx\nproperty float ny\nproperty float nz\n\
             property uchar red\nproperty uchar green\nproperty uchar blue\nproperty uchar alpha\n\
             property float s\nproperty float t\nelement face {}\n\
             property list uchar int vertex_indices\nend_header\n",
        mesh.vertices().len(),
        mesh.triangle_count(),
    )
    .into_bytes();
    for vertex in mesh.vertices() {
        let mut text = String::new();
        for value in vertex.position.into_iter().chain(vertex.normal) {
            if binary {
                bytes.extend_from_slice(&value.to_be_bytes());
            } else {
                write!(text, "{value} ").expect("text");
            }
        }
        if binary {
            bytes.extend_from_slice(&vertex.color);
        } else {
            for value in vertex.color {
                write!(text, "{value} ").expect("text");
            }
        }
        for value in vertex.uv {
            if binary {
                bytes.extend_from_slice(&value.to_be_bytes());
            } else {
                write!(text, "{value} ").expect("text");
            }
        }
        if !binary {
            text.push('\n');
            bytes.extend_from_slice(text.as_bytes());
        }
    }
    for triangle in mesh.indices().as_chunks::<3>().0 {
        if binary {
            bytes.push(3);
            for index in triangle {
                bytes.extend_from_slice(&index.to_be_bytes());
            }
        } else {
            bytes.extend_from_slice(
                format!("3 {} {} {}\n", triangle[0], triangle[1], triangle[2]).as_bytes(),
            );
        }
    }
    bytes
}

fn off(mesh: &Mesh, binary: bool) -> Vec<u8> {
    let mut bytes = if binary {
        b"OFF BINARY\n".to_vec()
    } else {
        b"OFF\n".to_vec()
    };
    if binary {
        for count in [mesh.vertices().len(), mesh.triangle_count(), 0] {
            bytes.extend_from_slice(&i32::try_from(count).expect("bounded count").to_be_bytes());
        }
    } else {
        bytes.extend_from_slice(
            format!("{} {} 0\n", mesh.vertices().len(), mesh.triangle_count()).as_bytes(),
        );
    }
    for vertex in mesh.vertices() {
        if binary {
            for coordinate in vertex.position {
                bytes.extend_from_slice(&coordinate.to_be_bytes());
            }
        } else {
            bytes.extend_from_slice(
                format!(
                    "{} {} {}\n",
                    vertex.position[0], vertex.position[1], vertex.position[2]
                )
                .as_bytes(),
            );
        }
    }
    for triangle in mesh.indices().as_chunks::<3>().0 {
        if binary {
            bytes.extend_from_slice(&3_i32.to_be_bytes());
            for index in triangle {
                bytes.extend_from_slice(&index.to_be_bytes());
            }
            bytes.extend_from_slice(&0_i32.to_be_bytes());
        } else {
            bytes.extend_from_slice(
                format!("3 {} {} {}\n", triangle[0], triangle[1], triangle[2]).as_bytes(),
            );
        }
    }
    bytes
}

fn ascii_stl(mesh: &Mesh) -> Vec<u8> {
    let mut text = String::from("solid mesh\n");
    for triangle in mesh.indices().as_chunks::<3>().0 {
        let first = usize::try_from(triangle[0]).expect("index");
        let normal = mesh.vertices()[first].normal;
        writeln!(
            text,
            "facet normal {} {} {}\nouter loop",
            normal[0], normal[1], normal[2]
        )
        .expect("text");
        for index in triangle {
            let p = mesh.vertices()[usize::try_from(*index).expect("index")].position;
            writeln!(text, "vertex {} {} {}", p[0], p[1], p[2]).expect("text");
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid mesh\n");
    text.into_bytes()
}

pub(super) struct EncodedSample {
    pub(super) extension: &'static str,
    pub(super) bytes: Vec<u8>,
    pub(super) preserves_color_and_uv: bool,
}

pub(super) fn encoded_samples(mesh: &Mesh) -> Vec<EncodedSample> {
    let mut samples = Vec::new();
    for (extension, format) in [
        ("stl", MeshWriteFormat::StlBinary),
        ("ply", MeshWriteFormat::PlyBinaryLittleEndian),
        ("obj", MeshWriteFormat::Obj),
    ] {
        let mut bytes = Vec::new();
        write_mesh(&mut bytes, mesh, format, MeshWriteOptions::default()).expect("write mesh");
        samples.push(EncodedSample {
            extension,
            bytes,
            preserves_color_and_uv: extension != "stl",
        });
    }
    let mut textured = mesh.clone();
    textured.set_texture(MeshTexture::white_1x1());
    samples.push(EncodedSample {
        extension: "glb",
        bytes: write_textured_glb(&textured).expect("write GLB"),
        preserves_color_and_uv: true,
    });
    samples.extend([
        EncodedSample {
            extension: "stl",
            bytes: ascii_stl(mesh),
            preserves_color_and_uv: false,
        },
        EncodedSample {
            extension: "ply",
            bytes: ply(mesh, false),
            preserves_color_and_uv: true,
        },
        EncodedSample {
            extension: "ply",
            bytes: ply(mesh, true),
            preserves_color_and_uv: true,
        },
        EncodedSample {
            extension: "off",
            bytes: off(mesh, false),
            preserves_color_and_uv: false,
        },
        EncodedSample {
            extension: "off",
            bytes: off(mesh, true),
            preserves_color_and_uv: false,
        },
    ]);
    samples
}

pub(super) fn read(extension: &str, bytes: &[u8]) -> Result<Mesh, FormatError> {
    dispatch_by_extension_shaded(extension, bytes, MeshShading::AsWritten)
}
