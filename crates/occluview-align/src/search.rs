//! Reviewable alignment search: validate the input, run the search, and classify every pose
//! by its evidence.

use glam::DQuat;

use crate::registration::{SearchResult, register};
use crate::search_input::{AlignmentInput, AlignmentInputError, InputField, SearchSettings};
use crate::search_result::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, FamilyEvidence, InputCheck, Metric, RefinementTermination,
    SearchProvenance, SearchWork, SeedOrigin,
};
use crate::{Rigid, SearchControl};

const MAX_TRIANGLES: usize = 8_000_000;

const MAX_VERTICES: usize = 12_000_000;

const MAX_SEEDS: usize = 32;

const MAX_LANDMARKS: usize = 128;

const CHECK_BLOCK: usize = 4_096;

const SIZE_CONFLICT: f64 = 0.01;

/// Search for reviewable finite corrections. `top_k` clamps to 1..=5 and oversized
/// inputs return one first-seed candidate with `Completion::ResourceLimit`.
///
/// # Errors
/// Returns the field and index of the first non-finite scalar. A canceled validation does not
/// run the search.
pub fn search_alignment(
    input: &AlignmentInput<'_>,
    settings: &SearchSettings,
    control: &SearchControl,
) -> Result<AlignmentSearchResult, AlignmentInputError> {
    let mut effective = settings.clone();
    effective.top_k = effective.top_k.clamp(1, 5);
    let too_large = [input.moving, input.fixed].iter().any(|mesh| {
        mesh.soup.triangle_count() > MAX_TRIANGLES || mesh.soup.vertex_count() > MAX_VERTICES
    }) || input.landmarks.len() > MAX_LANDMARKS
        || input.seeds.len() > MAX_SEEDS;
    let mut reasons = Vec::new();
    let (seeds, start) = if too_large {
        let start = input
            .seeds
            .first()
            .copied()
            .filter(Rigid::is_finite)
            .map(|seed| canonical_seed(seed, &mut reasons));
        (Vec::new(), start)
    } else {
        let seeds: Vec<Rigid> = input
            .seeds
            .iter()
            .map(|&seed| canonical_seed(seed, &mut reasons))
            .collect();
        let start = seeds.first().copied().filter(Rigid::is_finite);
        (seeds, start)
    };
    let mut result = initial_result(input, &effective, start, reasons);
    let unvalidated = if too_large {
        result.input_check = InputCheck::Partial {
            checked: 0,
            total: scalar_count(input),
        };
        Some(Completion::ResourceLimit)
    } else {
        validate(input, &effective, control, &mut result)?
    };
    if let Some(done) = unvalidated {
        result.completion = done;
        result.candidates[0]
            .reasons
            .push(EvidenceReason::UnvalidatedInput);
        if matches!(done, Completion::Deadline | Completion::Cancelled) {
            result.candidates[0]
                .reasons
                .push(EvidenceReason::BudgetExhausted);
        }
    } else {
        let request = AlignmentInput {
            seeds: &seeds,
            ..*input
        };
        let registration = register(&request, &effective, control);
        classify_candidates(registration, &effective, &mut result);
    }
    result.work.elapsed = control.elapsed();
    Ok(result)
}

fn initial_result(
    input: &AlignmentInput<'_>,
    settings: &SearchSettings,
    start: Option<Rigid>,
    mut reasons: Vec<EvidenceReason>,
) -> AlignmentSearchResult {
    reasons.push(EvidenceReason::UniquenessNotEstablished);
    AlignmentSearchResult {
        candidates: vec![AlignmentCandidate {
            id: CandidateId {
                family: SeedOrigin::Start as u8,
                proposal: 0,
            },
            pose: start.unwrap_or(Rigid::IDENTITY),
            confidence: Confidence::Weak,
            evidence: CandidateEvidence::default(),
            reasons,
            seeds: vec![SeedOrigin::Start],
            refinement: RefinementTermination::NotStarted,
        }],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork {
            retained_poses: 1,
            ..SearchWork::default()
        },
        provenance: SearchProvenance {
            settings: settings.clone(),
            threshold_set_id: "geometric-evidence-v2",
            algorithm_version: 40,
            input_revisions: [input.moving.revision, input.fixed.revision],
            masked: [
                input.moving.soup.mask.is_some(),
                input.fixed.soup.mask.is_some(),
            ],
        },
    }
}

fn classify_candidates(
    registration: SearchResult,
    settings: &SearchSettings,
    result: &mut AlignmentSearchResult,
) {
    let mut reasons = result.candidates[0].reasons.clone();
    append_registration_reasons(&registration, &mut reasons);
    result.completion = registration.stopped.unwrap_or(Completion::Complete);
    result.work.iterations = registration.rounds;
    result.work.examined_poses = registration
        .examined
        .iter()
        .map(|&(_, count)| u64::from(count))
        .sum();
    result.work.families = worked_families(&registration);
    if registration.found.is_empty() {
        let first = &mut result.candidates[0];
        first.evidence.eligible_area_mm2 = Metric::Measured(registration.areas);
        first.reasons = reasons;
        return;
    }
    reasons.retain(|reason| *reason != EvidenceReason::UniquenessNotEstablished);
    result.candidates = registration
        .found
        .into_iter()
        .map(|found| AlignmentCandidate {
            id: CandidateId {
                family: found.origin as u8,
                proposal: found.proposal,
            },
            pose: found.pose,
            confidence: Confidence::Weak,
            evidence: found.evidence,
            reasons: reasons.clone(),
            seeds: vec![found.origin],
            refinement: found.termination,
        })
        .collect();
    for candidate in &mut result.candidates {
        flag_size_conflict(candidate);
        crate::confidence::classify_candidate(
            candidate,
            result.completion,
            result.input_check,
            settings.profile,
        );
    }
    result.work.retained_poses = u32::try_from(result.candidates.len()).unwrap_or(u32::MAX);
}

fn append_registration_reasons(registration: &SearchResult, reasons: &mut Vec<EvidenceReason>) {
    if registration.omitted != [0; 2] {
        reasons.push(EvidenceReason::InvalidTopology);
    }
    if registration.coherent.contains(&Some(false)) {
        reasons.push(EvidenceReason::MissingNormals);
    }
    if let Some(rejection) = registration.landmark_rejection {
        reasons.push(EvidenceReason::LandmarkRejected(rejection));
    }
    if matches!(
        registration.stopped,
        Some(Completion::Deadline | Completion::Cancelled)
    ) {
        reasons.push(EvidenceReason::BudgetExhausted);
    }
}

fn worked_families(registration: &SearchResult) -> Vec<FamilyEvidence> {
    registration
        .examined
        .iter()
        .map(|&(family, examined)| FamilyEvidence {
            family,
            examined,
            retained: u32::try_from(
                registration
                    .found
                    .iter()
                    .filter(|found| found.origin == family)
                    .count(),
            )
            .unwrap_or(u32::MAX),
        })
        .collect()
}

fn flag_size_conflict(candidate: &mut AlignmentCandidate) {
    if matches!(candidate.evidence.size_trend, Metric::Measured(trend) if trend.abs() > SIZE_CONFLICT)
    {
        candidate
            .reasons
            .push(EvidenceReason::SuspectedUnitsOrDeformation);
    }
}

fn scalar_count(input: &AlignmentInput<'_>) -> usize {
    let landmarks = input
        .landmarks
        .iter()
        .map(|pair| {
            if pair.normals_local.is_some() {
                12usize
            } else {
                6
            }
        })
        .fold(0usize, usize::saturating_add);
    input
        .moving
        .soup
        .positions
        .len()
        .saturating_add(input.fixed.soup.positions.len())
        .saturating_add(24)
        .saturating_add(input.seeds.len().saturating_mul(7))
        .saturating_add(landmarks)
}

fn validate(
    input: &AlignmentInput<'_>,
    settings: &SearchSettings,
    control: &SearchControl,
    result: &mut AlignmentSearchResult,
) -> Result<Option<Completion>, AlignmentInputError> {
    let total = scalar_count(input);
    let mut checked = 0usize;
    if let Some(done) = control.checkpoint(settings.wall_limit) {
        result.input_check = InputCheck::Partial { checked, total };
        return Ok(Some(done));
    }
    let positions = [
        (input.moving.soup.positions, InputField::MovingPositions),
        (input.fixed.soup.positions, InputField::FixedPositions),
    ];
    for (values, field) in positions {
        for (block, chunk) in values.chunks(CHECK_BLOCK).enumerate() {
            if let Some(done) = control.checkpoint(settings.wall_limit) {
                result.input_check = InputCheck::Partial { checked, total };
                return Ok(Some(done));
            }
            if let Some(offset) = chunk.iter().position(|value| !value.is_finite()) {
                return Err(AlignmentInputError::NonFinite {
                    field,
                    index: block * CHECK_BLOCK + offset,
                });
            }
            checked += chunk.len();
        }
    }
    let finite = |field, values: &[f64], base: usize| match values
        .iter()
        .position(|value| !value.is_finite())
    {
        Some(offset) => Err(AlignmentInputError::NonFinite {
            field,
            index: base + offset,
        }),
        None => Ok(()),
    };
    finite(
        InputField::MovingAffine,
        &input.moving.world_from_local.to_cols_array(),
        0,
    )?;
    finite(
        InputField::FixedAffine,
        &input.fixed.world_from_local.to_cols_array(),
        0,
    )?;
    for (i, seed) in input.seeds.iter().enumerate() {
        finite(InputField::SeedRotation, &seed.rotation.to_array(), i * 4)?;
        finite(
            InputField::SeedTranslation,
            &seed.translation.to_array(),
            i * 3,
        )?;
    }
    let mut normals_checked = 0usize;
    for (i, pair) in input.landmarks.iter().enumerate() {
        finite(
            InputField::LandmarkMoving,
            &pair.moving_local.to_array(),
            i * 3,
        )?;
        finite(
            InputField::LandmarkFixed,
            &pair.fixed_local.to_array(),
            i * 3,
        )?;
        if let Some([moving, fixed]) = pair.normals_local {
            finite(
                InputField::LandmarkNormals,
                &moving.to_array(),
                normals_checked,
            )?;
            finite(
                InputField::LandmarkNormals,
                &fixed.to_array(),
                normals_checked + 3,
            )?;
            normals_checked += 6;
        }
    }
    Ok(None)
}

fn canonical_seed(seed: Rigid, reasons: &mut Vec<EvidenceReason>) -> Rigid {
    let q = seed.rotation.to_array();
    if !q.iter().all(|value| value.is_finite()) {
        return seed;
    }
    let max = q.into_iter().map(f64::abs).fold(0., f64::max);
    if max == 0. {
        reasons.push(EvidenceReason::InvalidSeed);
        return Rigid {
            rotation: DQuat::IDENTITY,
            translation: seed.translation,
        };
    }
    let scaled = DQuat::from_array(q.map(|x| x / max)).normalize();
    let sign = [scaled.w, scaled.z, scaled.y, scaled.x]
        .into_iter()
        .find(|x| *x != 0.)
        .unwrap_or(1.);
    Rigid {
        rotation: if sign < 0. { -scaled } else { scaled },
        translation: seed.translation,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use glam::{DAffine3, DQuat, DVec3};

    use occluview_geometry::surface::{CancelFlag, Soup};

    use super::{canonical_seed, search_alignment};
    use crate::{
        AlignmentInput, Completion, EvidenceReason, InputCheck, MeshInput, PointPair, Rigid,
        SearchControl, SearchSettings,
    };

    #[test]
    fn canonical_seed_returns_a_non_finite_rotation_unchanged() {
        for rotation in [
            DQuat::from_xyzw(f64::NAN, 0., 0., 1.),
            DQuat::from_array([f64::NAN; 4]),
        ] {
            let seed = Rigid {
                rotation,
                translation: DVec3::ZERO,
            };
            let mut reasons = Vec::new();
            let canonical = canonical_seed(seed, &mut reasons);
            assert_eq!(
                canonical.rotation.to_array().map(f64::to_bits),
                seed.rotation.to_array().map(f64::to_bits)
            );
            assert!(reasons.is_empty());
        }
    }

    #[test]
    fn a_zero_seed_rotation_reports_invalid_seed_and_keeps_translation() {
        let seed = Rigid {
            rotation: DQuat::from_array([0., 0., 0., 0.]),
            translation: DVec3::new(1., 2., 3.),
        };
        let mut reasons = Vec::new();
        let canonical = canonical_seed(seed, &mut reasons);
        assert_eq!(reasons, vec![EvidenceReason::InvalidSeed]);
        assert_eq!(canonical.rotation, DQuat::IDENTITY);
        assert_eq!(canonical.translation, seed.translation);
    }

    #[test]
    fn canonical_seed_normalizes_and_orients_the_rotation_and_keeps_the_translation() {
        let translation = DVec3::new(4., -5., 6.);
        let negative = Rigid {
            rotation: DQuat::from_xyzw(0., 0., 0., -2.),
            translation,
        };
        let mut reasons = Vec::new();
        let canonical = canonical_seed(negative, &mut reasons);
        let q = canonical.rotation.to_array();
        assert!((q[3] - 1.0).abs() < 1e-12, "{q:?}");
        assert!(q[..3].iter().all(|value| value.abs() < 1e-12), "{q:?}");
        assert_eq!(canonical.translation, translation);
        assert!(reasons.is_empty());
        let quarter_turn = Rigid {
            rotation: DQuat::from_xyzw(0., 0., -3., 0.),
            translation,
        };
        let canonical = canonical_seed(quarter_turn, &mut reasons);
        let q = canonical.rotation.to_array();
        assert!((q[2] - 1.0).abs() < 1e-12, "{q:?}");
        assert!(q[..2].iter().all(|value| value.abs() < 1e-12), "{q:?}");
        assert!(q[3].abs() < 1e-12, "{q:?}");
        assert_eq!(canonical.translation, translation);
        assert!(reasons.is_empty());
    }

    #[test]
    fn a_search_stopped_before_validation_returns_a_finite_start_pose() {
        let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
        let indices = [0, 1, 2];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        };
        let mesh = MeshInput {
            soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        };
        let seeds = [Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0.0, 0.0))];
        let input = AlignmentInput {
            moving: mesh,
            fixed: mesh,
            landmarks: &[],
            seeds: &seeds,
        };
        let result = search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::new(CancelFlag::new(), Duration::ZERO),
        )
        .unwrap();
        assert_eq!(result.completion, Completion::Deadline);
        assert!(matches!(
            result.input_check,
            InputCheck::Partial { checked: 0, .. }
        ));
        assert_eq!(result.candidates[0].pose, Rigid::IDENTITY);
    }

    #[test]
    fn a_non_finite_scalar_in_a_later_seed_reports_its_field_index() {
        let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
        let indices = [0, 1, 2];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        };
        let mesh = MeshInput {
            soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        };
        let seeds = [
            Rigid::IDENTITY,
            Rigid::new(DQuat::IDENTITY, DVec3::new(f64::NAN, 0., 0.)),
        ];
        let input = AlignmentInput {
            moving: mesh,
            fixed: mesh,
            landmarks: &[],
            seeds: &seeds,
        };
        assert_eq!(
            search_alignment(
                &input,
                &SearchSettings::default(),
                &SearchControl::default()
            ),
            Err(crate::AlignmentInputError::NonFinite {
                field: crate::InputField::SeedTranslation,
                index: 3,
            })
        );
    }

    #[test]
    fn invalid_triangle_ids_are_reported_when_no_surface_is_usable() {
        let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
        let indices = [0, u32::MAX, 2];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        };
        let mesh = MeshInput {
            soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        };
        let input = AlignmentInput {
            moving: mesh,
            fixed: mesh,
            landmarks: &[],
            seeds: &[],
        };
        let result = search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::default(),
        )
        .unwrap();
        assert_eq!(result.completion, Completion::NoUsableSurface);
        assert!(
            result.candidates[0]
                .reasons
                .contains(&EvidenceReason::InvalidTopology)
        );
    }

    #[test]
    fn landmark_normal_offsets_skip_landmarks_without_normals() {
        let positions = [0., 0., 0., 1., 0., 0., 0., 1., 0.];
        let indices = [0, 1, 2];
        let soup = Soup {
            positions: &positions,
            indices: &indices,
            mask: None,
        };
        let mesh = MeshInput {
            soup,
            world_from_local: DAffine3::IDENTITY,
            revision: 0,
        };
        let mut bad_moving = DVec3::Z;
        bad_moving.x = f64::NAN;
        let mut bad_fixed = DVec3::Z;
        bad_fixed.y = f64::NAN;
        let pairs = [
            PointPair {
                moving_local: DVec3::ZERO,
                fixed_local: DVec3::ZERO,
                normals_local: None,
            },
            PointPair {
                moving_local: DVec3::ZERO,
                fixed_local: DVec3::ZERO,
                normals_local: Some([bad_moving, DVec3::Z]),
            },
            PointPair {
                moving_local: DVec3::ZERO,
                fixed_local: DVec3::ZERO,
                normals_local: Some([DVec3::Z, bad_fixed]),
            },
        ];
        let input = AlignmentInput {
            moving: mesh,
            fixed: mesh,
            landmarks: &pairs,
            seeds: &[],
        };
        assert_eq!(
            search_alignment(
                &input,
                &SearchSettings::default(),
                &SearchControl::default()
            ),
            Err(crate::AlignmentInputError::NonFinite {
                field: crate::InputField::LandmarkNormals,
                index: 0,
            })
        );
        let skipped = [pairs[0], pairs[2]];
        let input = AlignmentInput {
            landmarks: &skipped,
            ..input
        };
        assert_eq!(
            search_alignment(
                &input,
                &SearchSettings::default(),
                &SearchControl::default()
            ),
            Err(crate::AlignmentInputError::NonFinite {
                field: crate::InputField::LandmarkNormals,
                index: 4,
            })
        );
    }
}
