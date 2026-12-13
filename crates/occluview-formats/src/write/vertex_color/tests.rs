use super::sample_bilinear;
use occluview_core::MeshTexture;

    /// A UV outside the atlas clamps to the edge, matching the renderer.
    #[test]
    fn a_uv_outside_the_atlas_clamps_to_the_edge() {
        let texture = MeshTexture::new(
            2,
            2,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        );
        assert_eq!(sample_bilinear(&texture, [-1.0, -1.0]), [1, 2, 3, 4]);
        assert_eq!(sample_bilinear(&texture, [2.0, 2.0]), [13, 14, 15, 16]);
        assert_eq!(sample_bilinear(&texture, [0.0, 0.0]), [1, 2, 3, 4]);
        assert_eq!(sample_bilinear(&texture, [0.25, 0.25]), [1, 2, 3, 4]);
        assert_eq!(sample_bilinear(&texture, [0.75, 0.75]), [13, 14, 15, 16]);
    }

    /// A 2x2 atlas at (0.375, 0.625) pins axis-to-fraction assignment.
    #[test]
    fn both_axes_use_their_own_fraction() {
        let texture = MeshTexture::new(
            2,
            2,
            vec![
                0, 0, 0, 255,
                200, 200, 200, 255,
                100, 100, 100, 255,
                255, 255, 255, 255,
            ],
        );
        assert_eq!(sample_bilinear(&texture, [0.375, 0.625]), [117, 117, 117, 255]);
    }

    #[test]
    fn a_non_finite_uv_is_neutral_white() {
        let texture = MeshTexture::new(1, 1, vec![9, 8, 7, 6]);
        assert_eq!(sample_bilinear(&texture, [f32::NAN, 0.0]), [255, 255, 255, 255]);
        assert_eq!(sample_bilinear(&texture, [0.0, f32::INFINITY]), [255, 255, 255, 255]);
    }
