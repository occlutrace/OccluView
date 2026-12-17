#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "synthetic descriptors are built from small integer seeds"
)]
use super::*;

fn description(seed: u32) -> Descriptor {
    let mut out = [0f32; DESCRIPTOR_LEN];
    for (slot, value) in out.iter_mut().enumerate() {
        *value = (((seed * 31 + slot as u32 * 17) % 97) as f32) / 97.;
    }
    out
}

#[test]
fn equal_descriptions_pair_mutually_and_come_first() {
    let moving: Vec<_> = (0..20).map(description).collect();
    let fixed: Vec<_> = (5..40).rev().map(description).collect();
    let matches = match_descriptions(&moving, &fixed, 1_000, 1_000);
    for found in &matches[..15] {
        assert!(found.mutual);
        assert_eq!(found.distance, 0.);
        assert_eq!(moving[found.moving as usize], fixed[found.fixed as usize]);
    }
    assert!(matches[15..].iter().all(|found| found.distance > 0.));
    assert_eq!(match_descriptions(&moving, &fixed, 1_000, 7).len(), 7);
    assert_eq!(matches, match_descriptions(&moving, &fixed, 1_000, 1_000));
}

#[test]
fn an_empty_side_gives_no_pairs() {
    let some: Vec<_> = (0..4).map(description).collect();
    assert!(match_descriptions(&some, &[], 10, 10).is_empty());
    assert!(match_descriptions(&[], &some, 10, 10).is_empty());
}

#[test]
fn a_zero_asked_budget_still_samples_the_first_entry() {
    let moving: Vec<_> = (0..4).map(description).collect();
    let fixed: Vec<_> = (0..4).map(description).collect();
    let matches = match_descriptions(&moving, &fixed, 0, 10);
    assert_eq!(matches.len(), 1);
    assert_eq!((matches[0].moving, matches[0].fixed), (0, 0));
    assert!(matches[0].mutual);
}
