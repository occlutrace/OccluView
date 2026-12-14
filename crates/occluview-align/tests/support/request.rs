use glam::DAffine3;
use occluview_align::{AlignmentInput, MeshInput, Soup};

/// Moving revision 1, fixed revision 2.
pub fn alignment_input<'a>(
    moving: Soup<'a>,
    fixed: Soup<'a>,
) -> AlignmentInput<'a> {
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
