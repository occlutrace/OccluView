//! Registration request fixture with identity frames for alignment tests.

use std::time::Duration;

use glam::DAffine3;

use occluview_align::{AlignmentInput, MeshInput, Soup};

/// Safety wall allowance for correctness searches in the alignment tests.
pub const TEST_SEARCH_SAFETY_ALLOWANCE: Duration = Duration::from_secs(600);

/// Request with identity world transforms, moving revision 1, fixed revision 2, and no landmarks or seeds.
pub fn alignment_input<'a>(moving: Soup<'a>, fixed: Soup<'a>) -> AlignmentInput<'a> {
    AlignmentInput {
        moving: MeshInput {
            soup: moving,
            world_from_local: DAffine3::IDENTITY,
            revision: 1,
        },
        fixed: MeshInput {
            soup: fixed,
            world_from_local: DAffine3::IDENTITY,
            revision: 2,
        },
        landmarks: &[],
        seeds: &[],
    }
}
