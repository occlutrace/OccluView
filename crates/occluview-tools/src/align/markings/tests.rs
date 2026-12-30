//! Behaviour tests for markings on both scans.

#![allow(clippy::expect_used, reason = "test bodies unwrap expected fixtures")]

use glam::DVec3;

use occluview_align::{EXCLUDED, INCLUDED, MaskEdit, Rigid};

use super::{AlignSide, AutomaticKeep, MarkedMesh, Markings, MaskCommand, MaskIdentity};

mod commands;
mod dabs;

const SUBJECT: u64 = 7;

fn excluded_count(mask: &[u8]) -> usize {
    mask.iter()
        .fold(0, |count, &slot| count + usize::from(slot == EXCLUDED))
}

fn on(vertex_count: usize) -> MaskIdentity {
    MaskIdentity {
        geometry: SUBJECT,
        vertex_count,
    }
}

fn marked(markings: &Markings, side: AlignSide, vertices: usize, vertex: usize) -> bool {
    markings
        .mask_for(side, on(vertices))
        .and_then(|mask| mask.get(vertex).copied())
        .is_some_and(|slot| slot == EXCLUDED)
}

/// A flat grid of vertices 1 mm apart, centered on the origin.
fn grid(side_vertices: usize) -> Vec<f32> {
    let mut positions = Vec::with_capacity(side_vertices * side_vertices * 3);
    #[allow(
        clippy::cast_precision_loss,
        reason = "Grid coordinates are small test integers converted to f32."
    )]
    for row in 0..side_vertices {
        for column in 0..side_vertices {
            positions.push(column as f32 - side_vertices as f32 / 2.0);
            positions.push(row as f32 - side_vertices as f32 / 2.0);
            positions.push(0.0);
        }
    }
    positions
}

fn mesh(positions: &[f32]) -> MarkedMesh<'_> {
    MarkedMesh {
        positions,
        pose: Rigid::IDENTITY,
        vertex_count: positions.len() / 3,
        geometry: SUBJECT,
    }
}

fn dab_at(center: DVec3, radius_mm: f64, erase: bool) -> MaskEdit {
    MaskEdit {
        center,
        radius_mm,
        erase,
    }
}

#[test]
fn paint_on_one_scan_leaves_the_other_scans_revision() {
    let positions = grid(5);
    let mut markings = Markings::default();
    let changed = markings.dab(
        AlignSide::Moving,
        &mesh(&positions),
        &dab_at(DVec3::ZERO, 1.0, false),
    );
    assert!(changed > 0);
    assert_eq!(markings.revision_of(AlignSide::Fixed), 0);
    assert_eq!(markings.revision_of(AlignSide::Moving), markings.revision());

    assert!(markings.swap_sides());
    assert_eq!(markings.revision_of(AlignSide::Fixed), markings.revision());
    assert_eq!(markings.revision_of(AlignSide::Moving), markings.revision());
}
