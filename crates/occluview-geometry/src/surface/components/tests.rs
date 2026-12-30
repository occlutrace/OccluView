use glam::DVec3;

use super::{Bounds, Joined};
use crate::surface::topology::NOT_KEPT;
use crate::surface::union_find::{join_components, root_of};
use crate::surface::{GeometryControl, KeyGroups, NO_GROUP};

/// Indexed triangles whose input vertices repeat positions; some triangles are skipped or are
/// connectors.
struct Patches {
    indices: Vec<u32>,
    position_of: Vec<u32>,
    skipped: Vec<bool>,
    slot_of: Vec<u32>,
    sources: Vec<u32>,
    bounds: Vec<Bounds>,
}

impl Patches {
    fn new(triangles: u32, vertices: u32, positions: u32) -> Self {
        let mut state = 0x9E37_79B9_7F4A_7C15u64 ^ u64::from(triangles);
        let mut draw = |limit: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u32::try_from((state >> 20) % u64::from(limit)).unwrap()
        };
        let mut patches = Self {
            indices: (0..triangles * 3).map(|_| draw(vertices)).collect(),
            position_of: (0..vertices).map(|_| draw(positions)).collect(),
            skipped: (0..triangles).map(|_| draw(9) == 0).collect(),
            slot_of: Vec::new(),
            sources: Vec::new(),
            bounds: Vec::new(),
        };
        for source in 0..triangles {
            if patches.skipped[source as usize] || draw(5) == 0 {
                patches.slot_of.push(NOT_KEPT);
                continue;
            }
            patches
                .slot_of
                .push(u32::try_from(patches.sources.len()).unwrap());
            patches.sources.push(source);
            let low = DVec3::new(f64::from(draw(50)) - 25.0, -0.0, f64::from(draw(9)));
            patches.bounds.push((low, low + DVec3::ONE));
        }
        patches
    }

    /// Boxes as they come from joining every input vertex in triangle order.
    fn serial_bounds(&self) -> Vec<Bounds> {
        let vertices = self.position_of.len();
        let mut parent: Vec<usize> = (0..vertices).collect();
        let mut sizes = vec![1; vertices];
        let mut first_at = vec![usize::MAX; vertices];
        for (source, ids) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            if self.skipped[source] {
                continue;
            }
            let ids = ids.map(|id| id as usize);
            for id in ids {
                let first = &mut first_at[self.position_of[id] as usize];
                if *first == usize::MAX {
                    *first = id;
                }
                join_components(&mut parent, &mut sizes, *first, id);
            }
            if self.slot_of[source] != NOT_KEPT {
                join_components(&mut parent, &mut sizes, ids[0], ids[1]);
                join_components(&mut parent, &mut sizes, ids[1], ids[2]);
            }
        }
        let mut boxes: Vec<Option<Bounds>> = vec![None; vertices];
        for (&source, &(low, high)) in self.sources.iter().zip(&self.bounds) {
            let anchor = self.indices[source as usize * 3] as usize;
            let entry = &mut boxes[root_of(&mut parent, anchor)];
            *entry = Some(entry.map_or((low, high), |(a, b)| (a.min(low), b.max(high))));
        }
        boxes.into_iter().flatten().collect()
    }

    fn bounds(&self) -> Vec<Bounds> {
        let groups = KeyGroups::build(
            self.indices.len(),
            |corner| {
                let position = self.position_of[self.indices[corner] as usize];
                (!self.skipped[corner / 3]).then_some([position, 0, 0])
            },
            || false,
        )
        .unwrap();
        assert_eq!(
            groups.group_of().contains(&NO_GROUP),
            self.skipped.contains(&true)
        );
        Joined {
            indices: &self.indices,
            input_vertices: self.position_of.len(),
            vertex_of: groups.group_of(),
            first_corner: groups.first(),
            slot_of: &self.slot_of,
            sources: &self.sources,
            facet_bounds: &self.bounds,
        }
        .bounds(&GeometryControl::unlimited())
        .unwrap()
    }
}

#[test]
fn boxes_and_their_order_are_those_of_joining_every_input_vertex() {
    let mut most = 0;
    for (triangles, vertices, positions) in [
        (30, 90, 60),
        (300, 2_000, 900),
        (400, 1_200, 1_200),
        (20_000, 90_000, 60_000),
    ] {
        let patches = Patches::new(triangles, vertices, positions);
        let expected = patches.serial_bounds();
        most = most.max(expected.len());
        assert_eq!(patches.bounds(), expected, "{triangles} triangles");
    }
    assert!(most > 100, "the patches must fall into many components");
}
