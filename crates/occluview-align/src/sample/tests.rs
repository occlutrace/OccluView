//! Sampling and bounds tests.

use glam::DVec3;

use occluview_geometry::surface::Soup;

use super::{bounds_of, sample_corners, sample_vertices};

#[test]
fn vertex_lookup_rejects_overflowing_indices() {
    for vertex in [usize::MAX, usize::MAX / 3, usize::MAX / 3 + 1] {
        assert_eq!(super::vertex_at(&[0.0, 0.0, 0.0], vertex), None);
    }
}

fn quad() -> (Vec<f32>, Vec<u32>) {
    (
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        vec![0, 1, 2, 0, 2, 3],
    )
}

#[test]
fn sampling_is_deterministic_and_bounded_by_the_budget() {
    let (positions, indices) = quad();
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let first = sample_vertices(soup, 2);
    let second = sample_vertices(soup, 2);
    assert_eq!(first, second);
    assert!(first.len() <= 2, "budget ignored: {first:?}");
}

#[test]
fn sampling_skips_masked_and_non_finite_vertices() {
    let (mut positions, indices) = quad();
    positions[0] = f32::NAN;
    let mask = [0u8, 1, 0, 0];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    };
    let sampled = sample_vertices(soup, 16);
    assert!(!sampled.contains(&0), "a NaN vertex was sampled");
    assert!(!sampled.contains(&1), "a masked vertex was sampled");
    assert_eq!(sampled, vec![2, 3]);
}

#[test]
fn sampling_refills_after_a_stride_would_alias_the_mask() {
    let positions = vec![0.0; 100 * 3];
    let mut mask = vec![crate::EXCLUDED; 100];
    mask[1] = crate::INCLUDED;
    let soup = Soup {
        positions: &positions,
        indices: &[],
        mask: Some(&mask),
    };

    let sampled = sample_vertices(soup, 8);

    assert_eq!(sampled, vec![1]);
}

#[test]
fn the_bounds_diagonal_spans_the_soup() {
    let (positions, indices) = quad();
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let Some((_, diagonal)) = bounds_of(soup) else {
        panic!("a quad has bounds");
    };
    assert!((diagonal - 2.0f64.sqrt()).abs() < 1e-9);
}

#[test]
fn an_empty_soup_has_no_extent_and_no_samples() {
    let soup = Soup {
        positions: &[],
        indices: &[],
        mask: None,
    };
    assert!(bounds_of(soup).is_none(), "an empty soup has no bounds");
    assert!(sample_vertices(soup, 8).is_empty());
}

#[test]
fn bounds_ignore_non_finite_vertices() {
    let positions = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, f32::NAN, 4.0, 0.0];
    let soup = Soup {
        positions: &positions,
        indices: &[],
        mask: None,
    };
    let Some((center, diagonal)) = bounds_of(soup) else {
        panic!("two finite vertices have bounds");
    };
    assert_eq!(center, DVec3::new(0.5, 0.0, 0.0));
    assert!((diagonal - 1.0).abs() < 1e-9);
    let all_nan = [f32::NAN; 6];
    let unusable = Soup {
        positions: &all_nan,
        indices: &[],
        mask: None,
    };
    assert!(bounds_of(unusable).is_none());
}

#[test]
fn masked_geometry_does_not_influence_bounds() {
    let (positions, indices) = quad();
    let mask = [1, 1, 0, 0];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    };
    let Some((center, diagonal)) = bounds_of(soup) else {
        panic!("the included vertices still have bounds");
    };
    assert_eq!(center, DVec3::new(0.5, 1.0, 0.0));
    assert!((diagonal - 1.0).abs() < 1e-9);
}

#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "the fixture grid uses small integer counts"
)]
fn emptiness_never_depends_on_the_sampling_budget() {
    let count = 250_000usize;
    let positions: Vec<f32> = (0..count).flat_map(|i| [i as f32, 0.0, 0.0]).collect();
    let indices: Vec<u32> = (0..count as u32).collect();
    let usable = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    for budget in [1usize, 7, 8_000, 40_000, 250_000] {
        assert!(
            !sample_vertices(usable, budget).is_empty(),
            "a fully usable soup must sample something at budget {budget}"
        );
    }

    let excluded = vec![1u8; count];
    let masked = Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&excluded),
    };
    for budget in [1usize, 8_000, 40_000] {
        assert!(
            sample_vertices(masked, budget).is_empty(),
            "a fully excluded soup must stay empty at budget {budget}"
        );
    }
}

#[test]
fn an_unusable_soup_is_empty_at_every_budget() {
    let positions: Vec<f32> = vec![f32::NAN; 300];
    let indices: Vec<u32> = (0..300).collect();
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    for budget in [8_000usize, 40_000] {
        assert!(sample_vertices(soup, budget).is_empty());
    }
}

#[test]
fn a_zero_budget_samples_nothing() {
    let (positions, indices) = quad();
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    assert!(sample_vertices(soup, 0).is_empty());
}

#[test]
fn bounds_of_returns_none_when_every_vertex_is_excluded() {
    let (positions, indices) = quad();
    let mask = [1, 1, 1, 1];
    let soup = Soup {
        positions: &positions,
        indices: &indices,
        mask: Some(&mask),
    };
    assert!(bounds_of(soup).is_none());
}

#[test]
fn corners_of_a_welded_mesh_sample_as_the_vertices_of_its_soup() {
    let (positions, indices) = quad();
    let welded = Soup {
        positions: &positions,
        indices: &indices,
        mask: None,
    };
    let soup_positions: Vec<f32> = indices
        .iter()
        .flat_map(|&v| positions[v as usize * 3..v as usize * 3 + 3].to_vec())
        .collect();
    let soup_indices: Vec<u32> = (0..6).collect();
    let soup = Soup {
        positions: &soup_positions,
        indices: &soup_indices,
        mask: None,
    };
    for budget in 1..=7 {
        let at = |soup: Soup<'_>, sample: Vec<u32>| -> Vec<Option<DVec3>> {
            sample
                .into_iter()
                .map(|v| super::vertex_at(soup.positions, v as usize))
                .collect()
        };
        assert_eq!(
            at(welded, sample_corners(welded, budget)),
            at(soup, sample_vertices(soup, budget)),
            "budget {budget}"
        );
    }
}
