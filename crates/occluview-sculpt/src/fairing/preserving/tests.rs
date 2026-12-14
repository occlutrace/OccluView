    use super::*;

    struct Cusp;

    impl FairingSurface for Cusp {
        fn vertex_count(&self) -> usize {
            3
        }

        fn position(&self, vertex: u32) -> DVec3 {
            match vertex {
                0 => -DVec3::X,
                1 => DVec3::Z,
                _ => DVec3::X,
            }
        }

        fn vertex_area(&self, _vertex: u32) -> f64 {
            1.0
        }

        fn neighbors(&self, vertex: u32) -> &[u32] {
            match vertex {
                0 | 2 => &[1],
                _ => &[0, 2],
            }
        }
    }

    #[test]
    fn preserving_fairing_refuses_invalid_weights_like_general_fairing() {
        let surface = Cusp;
        let mut scratch = FairingScratch::default();
        let mut out = Vec::new();
        fair_selection_preserving(
            &surface,
            &[(0, 0.0), (1, 1.0), (2, 0.0)],
            1.0,
            &mut scratch,
            &mut out,
        );
        assert!(!out.is_empty(), "the cusp must respond to valid smoothing");
        for weight in [1.5, -0.5, f64::NAN, f64::INFINITY] {
            let selection = [(0, 1.0), (1, weight), (2, 0.0)];
            fair_selection(&surface, &selection, 1.0, &mut scratch, &mut out);
            assert!(out.is_empty());
            fair_selection_preserving(&surface, &selection, 1.0, &mut scratch, &mut out);
            assert!(
                out.is_empty(),
                "invalid weight {weight} must refuse the selection"
            );
        }
    }

    #[test]
    fn shape_preserving_fairing_retains_a_broad_round_form() {
        struct RingSurface {
            positions: Vec<DVec3>,
            neighbors: Vec<Vec<u32>>,
        }
        impl crate::FairingSurface for RingSurface {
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

        let count = 64usize;
        let mut positions = Vec::with_capacity(count);
        let mut neighbors = Vec::with_capacity(count);
        for index in 0..count {
            let angle = std::f64::consts::TAU * index as f64 / count as f64;
            positions.push(DVec3::new(
                10.0 * angle.cos(),
                10.0 * angle.sin(),
                2.0 * angle.cos(),
            ));
            neighbors.push(vec![
                ((index + count - 1) % count) as u32,
                ((index + 1) % count) as u32,
            ]);
        }
        let surface = RingSurface {
            positions,
            neighbors,
        };
        let selection: Vec<(u32, f64)> = (0..count as u32).map(|vertex| (vertex, 1.0)).collect();
        let mut ordinary = Vec::new();
        let mut preserving = Vec::new();
        crate::fair_selection(
            &surface,
            &selection,
            4.0,
            &mut crate::FairingScratch::default(),
            &mut ordinary,
        );
        crate::fair_selection_preserving(
            &surface,
            &selection,
            4.0,
            &mut crate::FairingScratch::default(),
            &mut preserving,
        );
        let ordinary_peak = ordinary
            .iter()
            .find(|&&(vertex, _)| vertex == 0)
            .expect("the fairing output includes the first ring vertex")
            .1
            .z;
        let preserved_peak = preserving
            .iter()
            .find(|&&(vertex, _)| vertex == 0)
            .expect("the preserving output includes the first ring vertex")
            .1
            .z;
        assert!(preserved_peak > ordinary_peak + 0.1);
        assert!(preserved_peak <= 2.0 + 1e-8);
    }

    #[test]
    fn brush_preserving_fairing_starts_cold_after_a_general_solve_on_other_geometry() {
        use crate::FairingSurface;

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

        fn surface(side: usize, previous: bool) -> GridSurface {
            let mut positions = Vec::with_capacity(side * side);
            let mut neighbors = Vec::with_capacity(side * side);
            for y in 0..side {
                for x in 0..side {
                    let x_f = x as f64;
                    let y_f = y as f64;
                    let z = if previous {
                        f64::from(((x * 17 + y * 31) % 23) as u32) / 3.0
                    } else {
                        2.0 * (x_f * 0.17).sin() * (y_f * 0.13).cos()
                            + 0.25 * (x_f * 0.73 + y_f * 0.41).sin()
                    };
                    positions.push(DVec3::new(x_f, y_f, z));

                    let id = (y * side + x) as u32;
                    let mut row = Vec::with_capacity(4);
                    if y > 0 {
                        row.push(id - side as u32);
                    }
                    if x > 0 {
                        row.push(id - 1);
                    }
                    if x + 1 < side {
                        row.push(id + 1);
                    }
                    if y + 1 < side {
                        row.push(id + side as u32);
                    }
                    neighbors.push(row);
                }
            }
            GridSurface {
                positions,
                neighbors,
            }
        }

        let previous = surface(23, true);
        let current = surface(23, false);
        let selection: Vec<(u32, f64)> = (0..current.vertex_count() as u32)
            .map(|vertex| (vertex, 1.0))
            .collect();
        let mut reused_scratch = crate::FairingScratch::default();
        let mut previous_targets = Vec::new();
        crate::fair_selection(
            &previous,
            &selection,
            10.0,
            &mut reused_scratch,
            &mut previous_targets,
        );
        assert!(!previous_targets.is_empty());

        let mut reused_targets = Vec::new();
        crate::fair_selection_preserving(
            &current,
            &selection,
            10.0,
            &mut reused_scratch,
            &mut reused_targets,
        );
        let mut fresh_targets = Vec::new();
        crate::fair_selection_preserving(
            &current,
            &selection,
            10.0,
            &mut crate::FairingScratch::default(),
            &mut fresh_targets,
        );

        assert_eq!(reused_targets, fresh_targets);
    }
