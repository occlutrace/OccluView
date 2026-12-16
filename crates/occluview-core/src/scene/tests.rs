use glam::Vec3;

use crate::mesh::{Mesh, MeshTexture, Vertex};

use super::*;

fn colored_tri() -> Mesh {
    Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_color([120, 80, 70, 255]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)).with_color([121, 81, 71, 255]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_color([122, 82, 72, 255]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid colored mesh")
}

fn textured_tri() -> Mesh {
    let mut mesh = Mesh::new(
        None,
        vec![
            Vertex::at(Vec3::ZERO).with_uv([0.0, 0.0]),
            Vertex::at(Vec3::new(1.0, 0.0, 0.0)).with_uv([1.0, 0.0]),
            Vertex::at(Vec3::new(0.0, 1.0, 0.0)).with_uv([0.0, 1.0]),
        ],
        vec![0, 1, 2],
    )
    .expect("valid textured mesh");
    mesh.set_texture(MeshTexture::new(1, 1, vec![120, 80, 70, 255]));
    mesh
}

mod bbox;
mod import_units;
mod layers;
mod memory;
mod overlay;
mod picking;
