use super::*;

struct GridSurface {
    positions: Vec<DVec3>,
    neighbors: Vec<Vec<u32>>,
}

impl FairingSurface for GridSurface {
    fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    fn position(&self, vertex: u32) -> DVec3 {
        self.positions[vertex as usize]
    }

    fn vertex_area(&self, _vertex: u32) -> f64 {
        1.0
    }

    fn neighbors(&self, vertex: u32) -> &[u32] {
        &self.neighbors[vertex as usize]
    }
}

#[cfg(feature = "parallel")]
fn grid_surface(side: usize) -> GridSurface {
    let side_u32 = u32::try_from(side).expect("grid side fits the vertex index");
    let mut positions = Vec::with_capacity(side * side);
    let mut neighbors = Vec::with_capacity(side * side);
    for y in 0..side_u32 {
        for x in 0..side_u32 {
            let id = y * side_u32 + x;
            positions.push(DVec3::new(
                f64::from(x),
                f64::from(y),
                f64::from((x * 17 + y * 31) % 23) / 23.0,
            ));
            let mut row = Vec::with_capacity(4);
            if y > 0 {
                row.push(id - side_u32);
            }
            if x > 0 {
                row.push(id - 1);
            }
            if x + 1 < side_u32 {
                row.push(id + 1);
            }
            if y + 1 < side_u32 {
                row.push(id + side_u32);
            }
            neighbors.push(row);
        }
    }
    GridSurface {
        positions,
        neighbors,
    }
}

#[test]
fn fairing_refuses_unaddressable_neighbors_before_building_rows() {
    let surface = GridSurface {
        positions: vec![DVec3::ZERO],
        neighbors: vec![vec![u32::MAX]],
    };
    let mut scratch = FairingScratch::default();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        FairingJob::<DVec3>::new(&surface, &[(0, 1.0)], 1.0, &mut scratch)
    }));
    assert!(result.is_ok(), "invalid adjacency must not panic");
    assert!(result.ok().flatten().is_none());
    assert!(
        scratch.touched.is_empty(),
        "refusal must not populate scratch rows"
    );
}

#[test]
fn selection_without_a_movable_row_leaves_out_empty() {
    let surface = GridSurface {
        positions: vec![DVec3::ZERO; 2],
        neighbors: vec![vec![1], vec![0]],
    };
    let mut scratch = FairingScratch::default();
    let mut out = vec![(0, DVec3::X)];
    fair_selection(&surface, &[(0, 0.0), (1, 0.0)], 1.0, &mut scratch, &mut out);
    assert!(out.is_empty());
}

#[test]
fn invalid_or_overflowing_feature_size_leaves_out_empty() {
    let surface = GridSurface {
        positions: vec![DVec3::ZERO; 2],
        neighbors: vec![vec![1], vec![0]],
    };
    let mut scratch = FairingScratch::default();
    for feature_size_mm in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MAX] {
        let mut out = vec![(0, DVec3::X)];
        fair_selection(
            &surface,
            &[(0, 1.0), (1, 1.0)],
            feature_size_mm,
            &mut scratch,
            &mut out,
        );
        assert!(
            out.is_empty(),
            "feature size {feature_size_mm} must leave out empty"
        );
    }
}

#[test]
fn selection_with_a_duplicate_vertex_is_refused() {
    let surface = GridSurface {
        positions: vec![DVec3::ZERO, DVec3::X],
        neighbors: vec![vec![1], vec![0]],
    };
    assert!(!selection_is_valid(&surface, &[(0, 1.0), (0, 1.0)]));
    assert!(selection_is_valid(&surface, &[(0, 1.0), (1, 1.0)]));
    let mut out = vec![(0, DVec3::X)];
    fair_selection(
        &surface,
        &[(0, 1.0), (0, 1.0), (1, 1.0)],
        1.0,
        &mut FairingScratch::default(),
        &mut out,
    );
    assert!(out.is_empty());
}

#[cfg(feature = "parallel")]
#[test]
fn sparse_fairing_is_bit_identical_across_worker_counts_and_selection_order() {
    let surface = grid_surface(93);
    let vertex_count = u32::try_from(surface.vertex_count()).expect("grid fits the vertex index");
    let selection: Vec<(u32, f64)> = (0..vertex_count).map(|vertex| (vertex, 1.0)).collect();
    let reversed: Vec<(u32, f64)> = selection.iter().copied().rev().collect();
    let one_worker = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("one-worker pool builds");
    let four_workers = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .expect("four-worker pool builds");
    let mut one_scratch = FairingScratch::default();
    let mut four_scratch = FairingScratch::default();
    let mut first = Vec::new();
    let mut second = Vec::new();
    for _ in 0..2 {
        one_worker.install(|| {
            fair_selection(&surface, &reversed, 1.0, &mut one_scratch, &mut first);
        });
        four_workers.install(|| {
            fair_selection(&surface, &selection, 1.0, &mut four_scratch, &mut second);
        });
        assert!(!first.is_empty());
        assert_eq!(first, second);
    }
}

#[cfg(feature = "parallel")]
#[test]
fn a_restarted_job_solves_like_a_new_one() {
    let mut surface = grid_surface(20);
    let selection: Vec<(u32, f64)> = (0..400u32)
        .map(|vertex| (vertex, if vertex % 7 == 0 { 0.0 } else { 1.0 }))
        .collect();
    let mut scratch = FairingScratch::default();
    let mut job = FairingJob::<DVec3>::new(&surface, &selection, 2.0, &mut scratch).expect("job");
    job.advance(MAX_SOLVE_STEPS);

    for (vertex, position) in surface.positions.iter_mut().enumerate() {
        position.z += (vertex as f64 * 0.7).sin() * 0.05;
    }
    job.restart(&surface);
    job.advance(MAX_SOLVE_STEPS);
    let mut restarted = Vec::new();
    job.targets(&mut restarted);

    let mut fresh = Vec::new();
    fair_selection(
        &surface,
        &selection,
        2.0,
        &mut FairingScratch::default(),
        &mut fresh,
    );
    assert!(!fresh.is_empty());
    assert_eq!(restarted, fresh);
}

#[cfg(feature = "parallel")]
#[test]
fn a_height_solve_matches_the_position_solve_bit_for_bit() {
    let mut surface = grid_surface(20);
    for position in &mut surface.positions {
        *position = DVec3::new(position.z, 0.0, 0.0);
    }
    let selection: Vec<(u32, f64)> = (0..400u32)
        .map(|vertex| (vertex, if vertex % 7 == 0 { 0.0 } else { 0.8 }))
        .collect();
    let mut positions = Vec::new();
    fair_selection(
        &surface,
        &selection,
        2.0,
        &mut FairingScratch::default(),
        &mut positions,
    );
    let mut job = FairingJob::<f64>::new(&surface, &selection, 2.0, &mut FairingScratch::default())
        .expect("job");
    job.advance(MAX_SOLVE_STEPS);
    let mut heights = Vec::new();
    job.targets(&mut heights);

    assert!(!positions.is_empty());
    assert_eq!(heights.len(), positions.len());
    for (&(vertex, height), &(other, position)) in heights.iter().zip(&positions) {
        assert_eq!(vertex, other);
        assert_eq!(height.x.to_bits(), position.x.to_bits());
    }
}
