//! Fast thumbnail parser, clustering, and bounds tests.

#![allow(
    clippy::float_cmp,
    reason = "fast thumbnail tests compare exact fixture coordinates"
)]

mod normals;
mod obj;
mod obj_and_stl;
mod ply;
