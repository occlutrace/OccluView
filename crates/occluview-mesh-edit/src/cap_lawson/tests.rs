    use super::*;

    #[test]
    fn lawson_diagonal_choice_is_scale_independent() {
        for scale in [1.0e-20, 1.0e-4, 1.0, 1.0e20] {
            let uv = [
                Vec2::ZERO,
                Vec2::new(4.0, 0.0),
                Vec2::new(4.0, 3.0),
                Vec2::new(0.5, 1.0),
            ]
            .map(|point| point * scale);
            let mut cap = CapMesh::new(vec![[0, 1, 2], [0, 2, 3]]);
            cap.lawson(&uv, cap.edges_sorted().into_iter().collect());
            assert!(
                cap.owner_pair((1, 3)).is_some(),
                "the non-Delaunay diagonal must flip at scale {scale}: {:?}",
                cap.triangles()
            );
            assert!(cap.owner_pair((0, 2)).is_none());
        }
    }

    #[test]
    fn lawson_flips_a_non_delaunay_diagonal() {
        // Circumcircle of (0,0),(4,0),(4,3) has center (2,1.5), r=2.5; vertex
        // (0.5,1.0) lies strictly inside it, so diagonal (0,2) is not Delaunay.
        let uv = [
            Vec2::new(0.0, 0.0),
            Vec2::new(4.0, 0.0),
            Vec2::new(4.0, 3.0),
            Vec2::new(0.5, 1.0),
        ];
        let mut cap = CapMesh::new(vec![[0, 1, 2], [0, 2, 3]]);
        let seeds: BTreeSet<(usize, usize)> = cap.edges_sorted().into_iter().collect();
        cap.lawson(&uv, seeds);
        let has_flipped_diagonal = cap
            .triangles()
            .iter()
            .any(|t| t.contains(&1) && t.contains(&3));
        assert!(
            has_flipped_diagonal,
            "expected the flip to diagonal (1,3), got {:?}",
            cap.triangles()
        );
    }

    #[test]
    fn lawson_3d_flips_a_non_delaunay_quad() {
        let positions = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(4.0, 3.0, 0.0),
            Vec3::new(0.5, 1.0, 0.0),
        ];
        let mut cap = CapMesh::new(vec![[0, 1, 2], [0, 2, 3]]);
        let seeds: BTreeSet<(usize, usize)> = cap.edges_sorted().into_iter().collect();
        cap.lawson_in_space(&positions, seeds);
        let flipped = cap
            .triangles()
            .iter()
            .any(|t| t.contains(&1) && t.contains(&3));
        assert!(
            flipped,
            "the 3D quad must flip to diagonal (1,3), got {:?}",
            cap.triangles()
        );
    }

    #[test]
    fn bisect_keeps_owner_map_consistent() {
        let mut cap = CapMesh::new(vec![[0, 1, 2], [0, 2, 3]]);
        let mut suspects = BTreeSet::new();
        let owners = cap.owner_pair((0, 2)).expect("interior edge");
        cap.bisect((0, 2), owners, 4, &mut suspects);
        assert_eq!(cap.triangles().len(), 4);
        assert!(
            cap.owner_pair((0, 2)).is_none(),
            "split edge must be removed"
        );
        // Rebuild from scratch and compare owner maps.
        let rebuilt = CapMesh::new(cap.triangles().to_vec());
        let mut expected: Vec<_> = rebuilt.owners.iter().collect();
        let mut actual: Vec<_> = cap.owners.iter().collect();
        expected.sort();
        actual.sort();
        assert_eq!(
            actual, expected,
            "incremental owner map must equal a fresh rebuild"
        );
        assert!(suspects.contains(&(0, 4)) && suspects.contains(&(2, 4)));
    }

    #[test]
    fn lawson_is_deterministic() {
        let uv: Vec<Vec2> = (0..12)
            .map(|i| {
                let angle = std::f32::consts::TAU * (i as f32) / 12.0;
                Vec2::new(angle.cos(), angle.sin())
            })
            .chain([Vec2::new(0.1, 0.05)])
            .collect();
        let fan: Vec<[usize; 3]> = (1..11).map(|i| [0, i, i + 1]).collect();
        let run = || {
            let mut cap = CapMesh::new(fan.clone());
            let seeds: BTreeSet<(usize, usize)> = cap.edges_sorted().into_iter().collect();
            cap.lawson(&uv, seeds);
            cap.triangles().to_vec()
        };
        assert_eq!(run(), run());
    }
