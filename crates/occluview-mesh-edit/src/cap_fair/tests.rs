    use super::*;
    use crate::cap_support::TakenTriangles;
    use crate::cap_refine::{refine_cap, CapDomain, CapLevel};
    use crate::{EditVertex, GeneratedVertexPolicy};

    /// A round rim of `rim_len` vertices at height zero, its refined cap, and
    /// the support of a band of scan triangles from the rim out to the ring at
    /// `outside(angle)`.
    fn round_cap(
        rim_len: usize,
        radius: f32,
        outside: impl Fn(f32) -> Vec3,
    ) -> (Vec<Vec3>, RefinedCap, Vec<RimSupport>) {
        let angle =
            |index: usize| std::f32::consts::TAU * ((index % rim_len) as f32) / (rim_len as f32);
        let on_rim = |index: usize| {
            Vec3::new(
                radius * angle(index).cos(),
                radius * angle(index).sin(),
                0.0,
            )
        };
        let rim: Vec<Vec3> = (0..rim_len).map(on_rim).collect();
        let vertices: Vec<EditVertex> = rim
            .iter()
            .map(|point| EditVertex::at(point.to_array()))
            .collect();
        let fan: Vec<[usize; 3]> = (1..rim_len - 1).map(|i| [0, i, i + 1]).collect();
        let cap = refine_cap(
            &vertices,
            fan,
            CapDomain::Plane,
            &TakenTriangles::new(),
            GeneratedVertexPolicy::InterpolateBoundary,
        );
        let support = (0..rim_len)
            .map(|index| {
                RimSupport::across(on_rim(index), on_rim(index + 1), outside(angle(index + 1)))
            })
            .collect();
        (rim, cap, support)
    }

    /// A tube cut square across: the scan reaches the rim straight up the wall.
    /// The cap must rise and close over as a dome, with its middle well above
    /// the rim.
    #[test]
    fn a_cut_tube_is_closed_by_a_dome_that_continues_its_wall() {
        let (radius, edge) = (4.0_f32, 0.2_f32);
        let rim_len = 126; // edge ~0.2 mm, like the wall below it
        let (rim, cap, support) = round_cap(rim_len, radius, |angle| {
            Vec3::new(radius * angle.cos(), radius * angle.sin(), -edge)
        });
        assert!(cap.generated.len() > 1_000, "{}", cap.generated.len());

        let dome = shape_cap(&rim, &cap, &support, Continuity::Tangent);
        let top = dome.iter().map(|point| point.z).fold(f32::MIN, f32::max);
        assert!(
            top > radius * 0.3,
            "the cap rose {top:.2} mm over a {radius} mm tube: a lid, not a dome"
        );
        // It rises from the rim: next to it the cap goes up the wall's way.
        let mut near_rim = 0;
        for point in &dome {
            let from_axis = point.truncate().length();
            if from_axis > radius - 1.5 * edge {
                near_rim += 1;
                assert!(point.z > 0.0, "the cap dips at the rim: {point:?}");
                assert!(from_axis < radius + edge, "the cap bulges out: {point:?}");
            }
        }
        assert!(near_rim > rim_len / 2);

        let film = shape_cap(&rim, &cap, &support, Continuity::Position);
        assert!(
            film.iter().all(|point| point.z.abs() < 1e-3),
            "a soap film over a flat rim is flat"
        );
    }

    /// A flat sheet with a hole: the scan arrives level, and the cap stays in
    /// the sheet.
    #[test]
    fn a_hole_in_a_flat_sheet_is_closed_flat() {
        let radius = 3.0_f32;
        let (rim, cap, support) = round_cap(64, radius, |angle| {
            Vec3::new(
                (radius + 0.3) * angle.cos(),
                (radius + 0.3) * angle.sin(),
                0.0,
            )
        });
        let flat = shape_cap(&rim, &cap, &support, Continuity::Tangent);
        assert!(!flat.is_empty());
        assert!(flat.iter().all(|point| point.z.abs() < 1e-3));
        assert!(flat.iter().all(|point| point.truncate().length() < radius));
    }

    /// The shape does not depend on where the scan sits or how large it is.
    #[test]
    fn the_shape_is_the_same_far_from_the_origin_and_at_any_size() {
        let (rim, cap, support) = round_cap(48, 4.0, |angle| {
            Vec3::new(4.0 * angle.cos(), 4.0 * angle.sin(), -0.4)
        });
        let reference = shape_cap(&rim, &cap, &support, Continuity::Tangent);
        assert!(reference.iter().any(|point| point.z > 1.0));

        // The same cap, moved and resized as a whole.
        let placed = |scale: f32, offset: Vec3| {
            let place = |point: Vec3| point * scale + offset;
            let rim: Vec<Vec3> = rim.iter().map(|&point| place(point)).collect();
            let support: Vec<RimSupport> = support
                .iter()
                .map(|support| RimSupport {
                    conormal: support.conormal * scale,
                    area: support.area * scale * scale,
                })
                .collect();
            let cap = RefinedCap {
                generated: cap
                    .generated
                    .iter()
                    .map(|vertex| {
                        EditVertex::at(place(Vec3::from_array(vertex.position)).to_array())
                    })
                    .collect(),
                parents: cap.parents.clone(),
                levels: cap
                    .levels
                    .iter()
                    .map(|level| CapLevel {
                        vertex_count: level.vertex_count,
                        triangles: level.triangles.clone(),
                    })
                    .collect(),
            };
            shape_cap(&rim, &cap, &support, Continuity::Tangent)
        };
        for (scale, offset) in [
            (1.0_f32, Vec3::new(250.0, -180.0, 90.0)),
            (1.0e-6, Vec3::ZERO),
            (1.0e6, Vec3::ZERO),
        ] {
            let moved = placed(scale, offset);
            assert_eq!(reference.len(), moved.len());
            for (a, b) in reference.iter().zip(&moved) {
                let back = (*b - offset) / scale;
                assert!(
                    a.distance(back) < 2e-3,
                    "at scale {scale}, offset {offset:?}: {a:?} vs {back:?}"
                );
            }
        }
    }
