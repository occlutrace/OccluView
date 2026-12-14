//! Meshes and field helpers for the contact tests: flat plates, their
//! compositions, and the plumbing that turns a pair into a field.

// Each test binary uses a different subset of the fixtures.
#![allow(dead_code)]

use occluview_contact::{compute_contact_field, ContactField, ContactSettings};
use occluview_geometry::surface::{CancelFlag, Soup};

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    /// Interleaved xyz positions, in millimeters.
    pub positions: Vec<f32>,
    /// Triangle vertex indices, three per triangle.
    pub indices: Vec<u32>,
}

impl Mesh {
    /// Build a mesh from `points` in millimeters, narrowing each coordinate to f32.
    pub fn new(points: &[[f64; 3]], indices: &[u32]) -> Self {
        let mut positions = Vec::with_capacity(points.len() * 3);
        for point in points {
            positions.push(to_f32(point[0]));
            positions.push(to_f32(point[1]));
            positions.push(to_f32(point[2]));
        }
        Self {
            positions,
            indices: indices.to_vec(),
        }
    }

    /// Triangle soup over this mesh with no mask, so every vertex is included.
    pub fn soup(&self) -> Soup<'_> {
        Soup {
            positions: &self.positions,
            indices: &self.indices,
            mask: None,
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// Vertex `index` as `[x, y, z]` in millimeters. Panics when the index has
    /// no three-position entry.
    pub fn vertex(&self, index: usize) -> [f64; 3] {
        let offset = index * 3;
        [
            f64::from(self.positions[offset]),
            f64::from(self.positions[offset + 1]),
            f64::from(self.positions[offset + 2]),
        ]
    }
}

/// A flat plate spanning `[-half_x, half_x]` by `[-half_y, half_y]` at height `z_mm`,
/// split into `cells_x` by `cells_y` quads; the normal is +z unless `flip` reverses the winding.
// Six independent geometry parameters; the threshold is five in clippy.toml.
#[allow(clippy::too_many_arguments)]
pub fn plate(
    half_x: f64,
    half_y: f64,
    cells_x: usize,
    cells_y: usize,
    z_mm: f64,
    flip: bool,
) -> Mesh {
    let mut points = Vec::with_capacity((cells_x + 1) * (cells_y + 1));
    for row in 0..=cells_y {
        let y = -half_y + 2.0 * half_y * index_fraction(row, cells_y);
        for column in 0..=cells_x {
            let x = -half_x + 2.0 * half_x * index_fraction(column, cells_x);
            points.push([x, y, z_mm]);
        }
    }
    let stride = u32::try_from(cells_x + 1).unwrap_or(u32::MAX);
    let mut indices = Vec::with_capacity(cells_x * cells_y * 6);
    for row in 0..cells_y {
        for column in 0..cells_x {
            let row = u32::try_from(row).unwrap_or(u32::MAX);
            let column = u32::try_from(column).unwrap_or(u32::MAX);
            let corner = row * stride + column;
            let next_row = corner + stride;
            if flip {
                indices.extend_from_slice(&[corner, next_row, corner + 1]);
                indices.extend_from_slice(&[corner + 1, next_row, next_row + 1]);
            } else {
                indices.extend_from_slice(&[corner, corner + 1, next_row]);
                indices.extend_from_slice(&[corner + 1, next_row + 1, next_row]);
            }
        }
    }
    Mesh::new(&points, &indices)
}

/// One quad: two triangles spanning `[x0, x1] × [y0, y1]` at height `z_mm`.
/// The normal is +z when `flip` is false.
// Six independent geometry parameters; the threshold is five in clippy.toml.
#[allow(clippy::too_many_arguments)]
pub fn quad(x0: f64, x1: f64, y0: f64, y1: f64, z_mm: f64, flip: bool) -> Mesh {
    let points = [
        [x0, y0, z_mm],
        [x1, y0, z_mm],
        [x0, y1, z_mm],
        [x1, y1, z_mm],
    ];
    let indices: [u32; 6] = if flip {
        [0, 2, 1, 1, 2, 3]
    } else {
        [0, 1, 2, 1, 3, 2]
    };
    Mesh::new(&points, &indices)
}

/// Concatenates `meshes` in order, offsetting each mesh's indices by the vertices already added.
pub fn combine(meshes: &[Mesh]) -> Mesh {
    let mut combined = Mesh::default();
    for mesh in meshes {
        let offset = u32::try_from(combined.vertex_count()).unwrap_or(u32::MAX);
        combined.positions.extend_from_slice(&mesh.positions);
        combined
            .indices
            .extend(mesh.indices.iter().map(|index| index + offset));
    }
    combined
}

/// Contact field for `subject` against `antagonist` under the default settings.
pub fn field(subject: &Mesh, antagonist: &Mesh) -> ContactField {
    field_with(subject, antagonist, ContactSettings::default())
}

/// Contact field for the pair under `settings`, with a fresh cancel flag.
pub fn field_with(subject: &Mesh, antagonist: &Mesh, settings: ContactSettings) -> ContactField {
    measure(subject, antagonist, settings, &CancelFlag::new())
}

/// Contact field for a job whose cancel flag is set before the first vertex.
pub fn field_cancelled(subject: &Mesh, antagonist: &Mesh) -> ContactField {
    let cancel = CancelFlag::new();
    cancel.cancel();
    measure(subject, antagonist, ContactSettings::default(), &cancel)
}

/// One measurement with the given settings and cancellation flag.
fn measure(
    subject: &Mesh,
    antagonist: &Mesh,
    settings: ContactSettings,
    cancel: &CancelFlag,
) -> ContactField {
    compute_contact_field(subject.soup(), antagonist.soup(), settings, cancel)
}

/// How far along a run of `count` samples index `index` sits, in 0..=1.
fn index_fraction(index: usize, count: usize) -> f64 {
    if count == 0 {
        0.0
    } else {
        to_f64(index) / to_f64(count)
    }
}

#[allow(clippy::cast_possible_truncation)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

#[allow(clippy::cast_precision_loss)]
fn to_f64(value: usize) -> f64 {
    value as f64
}

/// Raw bit patterns of `values`, for exact equality checks.
pub fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|value| value.to_bits()).collect()
}

/// Rotate 90 degrees about +z: (x, y, z) becomes (-y, x, z).
pub fn rotate_z_90(mesh: &Mesh) -> Mesh {
    let points: Vec<[f64; 3]> = mesh
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|point| {
            [
                -f64::from(point[1]),
                f64::from(point[0]),
                f64::from(point[2]),
            ]
        })
        .collect();
    Mesh::new(&points, &mesh.indices)
}
