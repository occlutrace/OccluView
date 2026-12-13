    use super::*;

    #[test]
    fn session_construction_refuses_invalid_corners_without_panicking() {
        let outcome =
            std::panic::catch_unwind(|| SculptSession::new(vec![0.0, 0.0, 0.0], vec![0, 1, 2]));
        assert!(
            outcome.is_ok(),
            "invalid triangle corners must return an error"
        );
        assert!(matches!(
            outcome,
            Ok(Err(crate::SculptInputError::InvalidTriangleIndex))
        ));
    }

    #[test]
    fn session_construction_checks_complete_finite_mesh_buffers() {
        use crate::SculptInputError;
        let triangle = vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        for (positions, corners, expected) in [
            (vec![0.0], vec![], SculptInputError::IncompletePositions),
            (
                triangle.clone(),
                vec![0, 1],
                SculptInputError::IncompleteTriangles,
            ),
            (
                vec![f32::NAN, 0.0, 0.0],
                vec![],
                SculptInputError::NonFinitePositions,
            ),
            (
                vec![f32::INFINITY, 0.0, 0.0],
                vec![],
                SculptInputError::NonFinitePositions,
            ),
            (
                triangle.clone(),
                vec![0, 1, u32::MAX],
                SculptInputError::InvalidTriangleIndex,
            ),
        ] {
            assert_eq!(
                SurfaceTopology::new(&positions, &corners).err(),
                Some(expected)
            );
            assert_eq!(SculptSession::new(positions, corners).err(), Some(expected));
        }
        assert!(SculptSession::new(vec![], vec![]).is_ok());
        assert!(SculptSession::new(triangle, vec![0, 1, 2]).is_ok());
    }
