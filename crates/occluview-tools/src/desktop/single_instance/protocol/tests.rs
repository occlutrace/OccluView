//! Tests for the single-instance request envelope and acknowledgements.

use std::path::PathBuf;

use super::*;

mod envelope;
mod validation;

fn request(paths: &[&str], token: Option<&str>) -> OpenRequest {
    OpenRequest {
        paths: paths.iter().map(PathBuf::from).collect(),
        activation_token: token.map(str::to_string),
    }
}
