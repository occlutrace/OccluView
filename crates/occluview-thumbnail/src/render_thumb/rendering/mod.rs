//! Thumbnail rendering entry points selected for production or tests.

#[path = "production.rs"]
mod production;

#[cfg(test)]
#[path = "test_support.rs"]
mod test_support;

pub(super) use production::downsample_rgba_alpha_weighted;

#[cfg(test)]
pub(super) use production::{
    dilate_sparse_thumbnail_pixels, thumbnail_camera_for_bbox, thumbnail_camera_for_mesh,
    thumbnail_mesh_uniform, thumbnail_projection_matrix,
};

#[cfg(not(test))]
pub(super) use production::{render_mesh_thumbnail, render_mesh_thumbnail_with_adapter_policy};

#[cfg(test)]
pub(super) use test_support::{render_mesh_thumbnail, render_mesh_thumbnail_with_adapter_policy};
