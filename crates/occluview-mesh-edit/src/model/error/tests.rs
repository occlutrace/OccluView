use super::*;

fn match_every_mesh_edit_variant(error: &MeshEditError) {
    match error {
        MeshEditError::UnsupportedPointCloud
        | MeshEditError::InvalidSelectionLength { .. }
        | MeshEditError::MalformedMesh { .. }
        | MeshEditError::InvalidOptions { .. } => {}
    }
}

fn match_every_bridge_split_variant(error: &BridgeSplitError) {
    match error {
        BridgeSplitError::Mesh(_)
        | BridgeSplitError::InvalidRequest { .. }
        | BridgeSplitError::EmptyInput
        | BridgeSplitError::DegenerateInput { .. }
        | BridgeSplitError::DisconnectedInput { .. }
        | BridgeSplitError::OpenOrNonManifold { .. }
        | BridgeSplitError::NoIntersection
        | BridgeSplitError::TangentContact
        | BridgeSplitError::DiscLimitExceeded { .. }
        | BridgeSplitError::DiscTooSmall { .. }
        | BridgeSplitError::DamagedCutRim { .. }
        | BridgeSplitError::CapFailed { .. }
        | BridgeSplitError::InvalidOutput { .. }
        | BridgeSplitError::SeparationViolation { .. } => {}
    }
}

#[test]
fn every_mesh_edit_error_variant_renders_an_operator_message() {
    let variants = [
        MeshEditError::UnsupportedPointCloud,
        MeshEditError::InvalidSelectionLength {
            expected: 3,
            actual: 2,
        },
        MeshEditError::MalformedMesh {
            reason: "index out of range".to_string(),
        },
        MeshEditError::InvalidOptions {
            reason: "kerf must be positive".to_string(),
        },
    ];
    for variant in &variants {
        match_every_mesh_edit_variant(variant);
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occluview-") && !message.contains("occluview_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}

#[test]
fn every_bridge_split_error_variant_renders_an_operator_message() {
    let variants = [
        BridgeSplitError::Mesh(MeshEditError::UnsupportedPointCloud),
        BridgeSplitError::InvalidRequest {
            reason: "kerf must be positive".to_string(),
        },
        BridgeSplitError::EmptyInput,
        BridgeSplitError::DegenerateInput { faces: 1 },
        BridgeSplitError::DisconnectedInput { components: 2 },
        BridgeSplitError::OpenOrNonManifold {
            boundary_edges: 1,
            non_manifold_edges: 2,
            inconsistent_winding_edges: 3,
            non_manifold_vertices: 4,
        },
        BridgeSplitError::NoIntersection,
        BridgeSplitError::TangentContact,
        BridgeSplitError::DiscLimitExceeded {
            required_radius_mm: 2.0,
            max_radius_mm: 1.0,
        },
        BridgeSplitError::DiscTooSmall {
            disc_radius_mm: 1.0,
            required_radius_mm: 2.0,
        },
        BridgeSplitError::DamagedCutRim {
            reason: "open rim".to_string(),
        },
        BridgeSplitError::CapFailed {
            reason: "cap did not close".to_string(),
        },
        BridgeSplitError::InvalidOutput {
            side: "Part A",
            reason: "not manifold".to_string(),
        },
        BridgeSplitError::SeparationViolation {
            observed_mm: 0.1,
            requested_mm: 0.2,
        },
    ];
    for variant in &variants {
        match_every_bridge_split_variant(variant);
        let message = variant.to_string();
        assert!(!message.trim().is_empty(), "empty message for {variant:?}");
        assert!(
            !message.contains("occluview-") && !message.contains("occluview_"),
            "operator message names an internal crate: {message:?}"
        );
    }
}
