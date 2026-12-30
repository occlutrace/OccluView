//! Reviewable alignment search: validate the input, run the search, and classify every pose
//! by its evidence.

mod control;
mod input;
mod result;

pub use control::SearchControl;
pub use input::{
    AlignmentInput, AlignmentInputError, InputField, MeshInput, NormalPolicy, PointPair,
    RegionPolicy, SearchProfile, SearchSettings,
};
pub use result::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, FamilyEvidence, InputCheck, Metric, MissingReason, PassStatus,
    RefinementTermination, ResidualSummary, SearchProvenance, SearchWork, SeedOrigin,
};

use glam::DQuat;

use crate::Rigid;
use crate::registration::{SearchResult, register};

/// A 600 MB binary STL: 10 million triangles took 3 s and 2.6 GB to search.
const MAX_TRIANGLES: usize = 12_000_000;

/// Every one of those triangles with three vertices of its own.
const MAX_VERTICES: usize = 36_000_000;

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
mod tests;
