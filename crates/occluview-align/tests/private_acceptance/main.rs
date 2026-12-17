//! Private-corpus acceptance, opt-in and ignored by default, together with the
//! manifest, path and receipt checks that run in every test run. The acceptance
//! contract is in `private-acceptance.md`.
#![allow(
    clippy::panic,
    clippy::expect_used,
    reason = "a failed acceptance run must stop the harness"
)]
#![allow(
    clippy::cast_possible_truncation,
    reason = "asset coordinates are narrowed to f32"
)]
mod case;

mod manifest;

mod receipt;

mod validation;

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

use occluview_align::{
    AlignmentCandidate, AlignmentSearchResult, CandidateEvidence, CandidateId, Completion,
    Confidence, EvidenceReason, InputCheck, RefinementTermination, Rigid, SearchProfile,
    SearchProvenance, SearchSettings, SearchWork,
};

use case::{not_verified_candidates_pass, run_case, verify_corpus_unchanged};
use manifest::{
    AssetSpec, Case, ConfidenceSpec, ControlLandmark, Expectation, ExpectedReason, Manifest,
    NormalPolicySpec, PoseQualityBounds, ProfileSpec, RegionSpec, SearchSpec, TransformTolerance,
    TruthPose, resolve_asset, valid_relative_file, validate_manifest,
};
use receipt::{SourceRecord, corpus_digest, receipt_document, sha256, write_progress};

use validation::{TempDir, manifest_with, valid_pose_case};

#[test]
#[ignore = "requires an explicitly supplied private manifest and corpus"]
fn private_acceptance_manifest() {
    let manifest_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_MANIFEST").expect("OCCLUVIEW_PRIVATE_MANIFEST is required"),
    );
    let corpus_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_CORPUS").expect("OCCLUVIEW_PRIVATE_CORPUS is required"),
    );
    let result_path = PathBuf::from(
        env::var_os("OCCLUVIEW_PRIVATE_RESULT").expect("OCCLUVIEW_PRIVATE_RESULT is required"),
    );
    let manifest_path = manifest_path
        .canonicalize()
        .expect("private manifest is unavailable");
    let corpus_root = corpus_path
        .canonicalize()
        .expect("private corpus is unavailable");
    assert!(corpus_root.is_dir(), "private corpus is not a directory");
    let manifest_bytes = fs::read(&manifest_path).expect("private manifest is unavailable");
    let manifest_sha = sha256(&manifest_bytes);
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)
        .unwrap_or_else(|_| panic!("private manifest is invalid JSON or does not match schema"));
    validate_manifest(&manifest);

    let mut results = Vec::with_capacity(manifest.cases.len());
    let mut source_records: Vec<SourceRecord> = Vec::with_capacity(manifest.cases.len() * 2);
    for case in &manifest.cases {
        let (case_result, records) = run_case(case, &corpus_root);
        let passed = case_result.passed;
        results.push(case_result);
        source_records.extend(records);
        write_progress(&result_path, &manifest_sha, &results);
        assert!(
            passed,
            "private acceptance case {} did not meet its manifest contract",
            case.id
        );
    }

    let manifest_after =
        fs::read(&manifest_path).expect("private manifest changed during acceptance");
    assert_eq!(
        sha256(&manifest_after),
        manifest_sha,
        "private manifest changed during acceptance"
    );
    verify_corpus_unchanged(&manifest, &corpus_root, &source_records);

    let corpus_sha = corpus_digest(&manifest_sha, &source_records);
    let final_document = receipt_document(&manifest_sha, Some(corpus_sha.as_str()), true, &results);
    fs::write(
        &result_path,
        serde_json::to_vec_pretty(&final_document).expect("acceptance results serialize"),
    )
    .expect("acceptance result writes");
}

#[test]
fn changing_asset_bytes_changes_content_identity_at_same_name_and_size() {
    let before = b"same-name-and-size:AAAA";
    let after = b"same-name-and-size:BBBB";
    assert_eq!(before.len(), after.len());
    let left = corpus_digest(
        &[7; 32],
        &[(
            "case_0123456789ab".into(),
            "arch/scan.stl".into(),
            sha256(before),
        )],
    );
    let right = corpus_digest(
        &[7; 32],
        &[(
            "case_0123456789ab".into(),
            "arch/scan.stl".into(),
            sha256(after),
        )],
    );
    assert_ne!(left, right);
}

#[test]
fn not_verified_rejects_verified_candidate_after_weak_selected_candidate() {
    let mut result = AlignmentSearchResult {
        candidates: vec![
            AlignmentCandidate {
                id: CandidateId {
                    family: 0,
                    proposal: 0,
                },
                pose: Rigid::IDENTITY,
                confidence: Confidence::Weak,
                evidence: CandidateEvidence::default(),
                reasons: vec![EvidenceReason::InsufficientSupport],
                seeds: Vec::new(),
                refinement: RefinementTermination::NotStarted,
            },
            AlignmentCandidate {
                id: CandidateId {
                    family: 1,
                    proposal: 0,
                },
                pose: Rigid::IDENTITY,
                confidence: Confidence::Verified,
                evidence: CandidateEvidence::default(),
                reasons: vec![EvidenceReason::CloseRival],
                seeds: Vec::new(),
                refinement: RefinementTermination::NotStarted,
            },
        ],
        completion: Completion::Complete,
        input_check: InputCheck::Complete,
        work: SearchWork::default(),
        provenance: SearchProvenance {
            settings: SearchSettings::for_profile(SearchProfile::Standard),
            threshold_set_id: "private-acceptance-test",
            algorithm_version: 1,
            input_revisions: [0, 0],
            masked: [false, false],
        },
    };

    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));

    // With the rival capped at `Ambiguous`, every candidate meets the ceiling; the required
    // reason still applies to the selected candidate only.
    result.candidates[1].confidence = Confidence::Ambiguous;
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "close_rival",
    ));
    assert!(not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));

    result.candidates[1].confidence = Confidence::Probable;
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Ambiguous,
        "insufficient_support",
    ));

    result.candidates.clear();
    assert!(!not_verified_candidates_pass(
        &result,
        Confidence::Probable,
        "insufficient_support",
    ));
}
