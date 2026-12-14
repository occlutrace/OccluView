//! The registration pipeline: read both scans, propose starts from seeds,
//! landmarks and surface shape, seat every start, and rank the seated poses by
//! read evidence.

use std::time::Instant;

use super::evidence;
use super::seat;
use super::seat::{seat, Meet, Probe, Schedule, Target};
use super::solve;
use super::starts;
use super::starts::{apart, shortlist, Described, Start, Starts};
use super::surface::{self, Layout, ReadScan};
use super::{SeatedPose, SearchResult};
use crate::{
    AlignmentInput, CandidateEvidence, Completion, Metric, MissingReason, NormalPolicy,
    RefinementTermination, Rigid, SearchControl, SearchProfile, SearchSettings, SeedOrigin,
};

/// Fine spacing floor in millimeters; a larger surface gets a wider one.
const FINE_MM: f64 = 0.3;

/// Sampled points the fine spacing aims at.
const FINE_POINTS: f64 = 300_000.;

/// Sampled points the coarse spacing aims at.
const COARSE_POINTS: f64 = 3_000.;

/// Clamp for the smaller surface's coarse spacing, in millimeters.
const COARSE_RANGE: [f64; 2] = [0.5, 1.];

/// Upper bound on the larger surface's coarse point count.
const COARSE_MAX_POINTS: f64 = 9_000.;

/// Points per cell in the density estimate.
const POINTS_PER_CELL: f64 = 1.5;

/// Coarse starts kept after the first shortlist.
const COARSE_KEPT: usize = 8;

/// Starts kept from the coarse stage for fine seating.
const FINE_KEPT: usize = 5;

/// Seating reaches for the coarse stage, in coarse spacings.
const COARSE_REACH: [f64; 3] = [3., 2., 1.5];

/// Seating reaches for the fine stage, in millimeters, each floored at two fine
/// spacings.
const FINE_REACH: [f64; 2] = [1.2, 0.6];

/// Reaches for exact seating and the exact drift measure, in millimeters.
const EXACT_REACH: [f64; 2] = [0.4, 0.25];

/// Rounds per reach in the fine and exact stages.
const ROUNDS: u32 = 12;

/// Rounds per reach in the coarse stage.
const COARSE_ROUNDS: u32 = 8;

/// Least cosine between normals during coarse seating.
const ROUGH_FACING: f64 = 0.3;

/// Probes per coarse cloud.
const COARSE_PROBES: usize = 4_000;

/// Probes from the moving fine cloud when seating.
const SEAT_PROBES: usize = 6_000;

/// Probes per fine cloud when reading evidence.
const READ_PROBES: usize = 20_000;

/// A rival is kept when its support reaches this share of the best; landmark
/// starts are kept regardless.
const RIVAL_SHARE: f64 = 0.25;

/// Coarse poses closer than this, rms in coarse spacings, are one answer.
const SAME_COARSE: f64 = 1.;

/// Seated poses closer than this, rms in millimeters, are one answer.
const SAME_MM: f64 = 0.25;

/// A pose closer than this to a better one without a small final step lies in
/// its basin.
const SAME_BASIN_MM: f64 = 1.;

/// Reach of the size-trend fit, in millimeters.
const SIZE_REACH: f64 = 2.;

/// Rounds of each leave-out seating in the drift measure.
const LEFT_OUT_ROUNDS: u32 = 3;

#[cfg(feature = "search-probe")]
fn trace_stage(stage: &str, since: Instant, detail: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stdout().lock(),
        "ALIGN_STAGE {stage} at={:.3}s {detail}",
        since.elapsed().as_secs_f64()
    );
}

#[cfg(not(feature = "search-probe"))]
fn trace_stage(_: &str, _: Instant, _: std::fmt::Arguments<'_>) {}

/// Both scans read, and the probes every stage takes of them.
struct Search<'a> {
    settings: &'a SearchSettings,
    control: &'a SearchControl,
    began: Instant,
    layout: Layout,
    moving: ReadScan,
    fixed: ReadScan,
    moving_coarse: Vec<Probe>,
    fixed_coarse: Vec<Probe>,
    moving_seat: Vec<Probe>,
    moving_read: Vec<Probe>,
    fixed_read: Vec<Probe>,
}

impl Search<'_> {
    /// Polled before feature starts, in every seating round, and before ranking;
    /// support sums never poll it, and evidence reads poll it only through their
    /// leave-out seating.
    fn ended(&self) -> Option<Completion> {
        self.control.checkpoint(self.settings.wall_limit)
    }

    fn seating_ended(&self) -> Option<RefinementTermination> {
        self.ended().map(|done| {
            if done == Completion::Cancelled {
                RefinementTermination::Cancelled
            } else {
                RefinementTermination::Deadline
            }
        })
    }

    /// Move a world pose into the work frame centered at the layout origin.
    fn to_work(&self, pose: Rigid) -> Rigid {
        let origin = self.layout.origin;
        Rigid::new(
            pose.rotation,
            pose.rotation * origin + pose.translation - origin,
        )
    }

    /// Move a work-frame pose back into world coordinates.
    fn to_world(&self, pose: Rigid) -> Rigid {
        let origin = self.layout.origin;
        Rigid::new(
            pose.rotation,
            pose.translation + origin - pose.rotation * origin,
        )
    }

    /// Every motion to try: seeds and landmarks, then unless local the ones
    /// the surfaces suggest.
    fn starts(&self, input: &AlignmentInput<'_>, out: &mut SearchResult) -> Vec<Start> {
        let signs: &[f64] = match self.settings.normal_policy {
            NormalPolicy::Match => &[1.],
            NormalPolicy::Opposed => &[-1.],
            NormalPolicy::Unsigned => &[1., -1.],
        };
        let landmark = starts::landmark(
            input,
            self.layout.origin,
            &self.moving.fine,
            &self.fixed.fine,
        );
        out.landmark_rejection = landmark.and_then(Result::err);
        let mut all = Starts::default();
        for &sign in signs {
            if input.seeds.is_empty() {
                all.add(Rigid::IDENTITY, SeedOrigin::Start, sign);
            }
            for seed in input.seeds {
                all.add(self.to_work(*seed), SeedOrigin::Start, sign);
            }
            if let Some(Ok(pose)) = landmark {
                all.add(pose, SeedOrigin::Landmarks, sign);
            }
        }
        let stop = || self.ended().is_some();
        if self.settings.profile != SearchProfile::Local && !stop() {
            let fixed = Described::new(&self.fixed.coarse, 1.);
            for &sign in signs {
                let family = if sign > 0. {
                    SeedOrigin::FeatureSame
                } else {
                    SeedOrigin::FeatureOpposed
                };
                let motions = starts::look_alike(&self.moving.coarse, &fixed, sign, &stop);
                trace_stage(
                    "look-alike",
                    self.began,
                    format_args!(
                        "sign={sign} support={:?}",
                        motions.iter().map(|m| m.support).collect::<Vec<_>>()
                    ),
                );
                for motion in motions {
                    all.add(motion.pose, family, sign);
                }
                for pose in starts::principal(&self.moving.coarse, &self.fixed.coarse) {
                    all.add(pose, SeedOrigin::PrincipalFrame, sign);
                }
            }
        }
        out.examined = [
            SeedOrigin::Start,
            SeedOrigin::Landmarks,
            SeedOrigin::FeatureSame,
            SeedOrigin::FeatureOpposed,
            SeedOrigin::PrincipalFrame,
        ]
        .map(|family| (family, all.next_proposal(family)))
        .to_vec();
        all.0
    }

    fn support<M: Target, F: Target>(
        start: &Start,
        moving: (&[Probe], &M),
        fixed: (&[Probe], &F),
        reach: f64,
        facing: f64,
    ) -> f64 {
        let meet = Meet {
            sign: start.sign,
            facing,
        };
        seat::support(moving.0, fixed.1, start.pose, reach, meet)
            + seat::support(fixed.0, moving.1, start.pose.inverse(), reach, meet)
    }

    fn coarse_support(&self, start: &Start, spacings: f64) -> f64 {
        Self::support(
            start,
            (&self.moving_coarse, &self.moving.coarse),
            (&self.fixed_coarse, &self.fixed.coarse),
            spacings * self.layout.coarse_mm,
            ROUGH_FACING,
        )
    }

    /// Seat `start` with a plan of reaches, rounds per reach, and least facing
    /// cosine.
    fn seat_on<T: Target>(
        &self,
        start: &mut Start,
        probes: &[Probe],
        target: &T,
        plan: (&[f64], u32, f64),
    ) -> u64 {
        let (reaches, rounds, facing) = plan;
        let seated = seat(
            probes,
            target,
            start.pose,
            &Schedule {
                meet: Meet {
                    sign: start.sign,
                    facing,
                },
                reaches,
                rounds,
                stop: &|| self.seating_ended(),
            },
        );
        start.pose = seated.pose;
        start.termination = seated.termination;
        u64::from(seated.rounds)
    }

    /// Seat and shortlist starts on the coarse clouds.
    fn seat_coarse(&self, starts: &mut Vec<Start>) -> u64 {
        let same = SAME_COARSE * self.layout.coarse_mm;
        for start in starts.iter_mut() {
            if self.ended().is_some() {
                break;
            }
            start.support = self.coarse_support(start, COARSE_REACH[0]);
        }
        shortlist(starts, &self.moving_coarse, same, COARSE_KEPT);
        let reaches = COARSE_REACH.map(|spacings| spacings * self.layout.coarse_mm);
        let mut rounds = 0;
        for start in starts.iter_mut() {
            rounds += self.seat_on(
                start,
                &self.moving_coarse,
                &self.fixed.coarse,
                (&reaches, COARSE_ROUNDS, ROUGH_FACING),
            );
            start.support = self.coarse_support(start, COARSE_REACH[2]);
        }
        shortlist(starts, &self.moving_coarse, same, FINE_KEPT);
        rounds
    }

    /// Fine clouds: seat, shortlist, and drop rivals far behind the best. Returns
    /// the rounds taken and the support of the best dropped rival.
    fn seat_fine(&self, starts: &mut Vec<Start>) -> (u64, f64) {
        let reaches = self.fine_reaches();
        let mut rounds = 0;
        for start in starts.iter_mut() {
            rounds += self.seat_on(
                start,
                &self.moving_seat,
                &self.fixed.fine,
                (&reaches, ROUNDS, evidence::FACING),
            );
            start.support = Self::support(
                start,
                (&self.moving_read, &self.moving.fine),
                (&self.fixed_read, &self.fixed.fine),
                evidence::COMMON_MM,
                evidence::FACING,
            );
        }
        let most = self.settings.top_k.clamp(1, 5);
        shortlist(starts, &self.moving_coarse, SAME_MM, most);
        // The result cap applies after the shortlist given-start exception.
        starts.truncate(most);
        let best = starts.first().map_or(0., |start| start.support);
        let (mut behind, mut rank) = (0f64, 0usize);
        starts.retain(|start| {
            rank += 1;
            let keep = rank == 1
                || start.origin == SeedOrigin::Landmarks
                || start.support >= best * RIVAL_SHARE;
            if !keep {
                behind = behind.max(start.support);
            }
            keep
        });
        (rounds, behind)
    }

    /// Seat starts on the indexed fixed triangles when available.
    fn seat_exact(&self, starts: &mut [Start]) -> u64 {
        let Some(target) = self.fixed.indexed() else {
            return 0;
        };
        let mut rounds = 0;
        for start in starts {
            rounds += self.seat_on(
                start,
                &self.moving_seat,
                &target,
                (&EXACT_REACH, ROUNDS, evidence::FACING),
            );
        }
        rounds
    }

    /// What a pose is worth, on triangles when indexed, else on fine clouds.
    fn evidence(&self, start: &Start) -> CandidateEvidence {
        let mut found = match (self.moving.indexed(), self.fixed.indexed()) {
            (Some(moving), Some(fixed)) => self.read(start, &moving, &fixed, EXACT_REACH[1]),
            (Some(moving), None) => self.read(start, &moving, &self.fixed.fine, self.cloud_reach()),
            (None, Some(fixed)) => self.read(start, &self.moving.fine, &fixed, EXACT_REACH[1]),
            (None, None) => self.read(
                start,
                &self.moving.fine,
                &self.fixed.fine,
                self.cloud_reach(),
            ),
        };
        found.original_surface_exact =
            [self.moving.indexed().is_some(), self.fixed.indexed().is_some()];
        found
    }

    /// Fine seating reaches in millimeters, each floored at two fine spacings.
    fn fine_reaches(&self) -> [f64; 2] {
        FINE_REACH.map(|reach| reach.max(self.layout.fine_mm * 2.))
    }

    /// Evidence reach against a cloud target: the second fine reach.
    fn cloud_reach(&self) -> f64 {
        self.fine_reaches()[1]
    }

    /// Read one pose in both directions within the common-distance cutoff and
    /// measure leave-out drift at `tightest` when the common region determines it.
    fn read<M: Target, F: Target>(
        &self,
        start: &Start,
        moving: &M,
        fixed: &F,
        tightest: f64,
    ) -> CandidateEvidence {
        let meet = Meet {
            sign: start.sign,
            facing: evidence::FACING,
        };
        let read_stride = surface::stride(&self.moving.fine, READ_PROBES);
        let seat_stride = surface::stride(&self.moving.fine, SEAT_PROBES);
        let trained = move |ordinal: usize| (ordinal * read_stride).is_multiple_of(seat_stride);
        let forward = evidence::read_pose(&self.moving_read, &trained, fixed, start.pose, meet);
        let backward = evidence::read_pose(
            &self.fixed_read,
            &|_| false,
            moving,
            start.pose.inverse(),
            meet,
        );
        let mut found =
            evidence::combine_readings(&forward, &backward, [self.moving.area, self.fixed.area]);
        if let Some(trend) =
            evidence::size_trend(&self.moving_seat, fixed, start.pose, SIZE_REACH, meet)
        {
            found.size_trend = Metric::Measured(trend);
        }
        // Weak support skips the drift measure.
        let drift = crate::confidence::Support::from_evidence(&found)
            .filter(crate::confidence::Support::sufficient)
            .and_then(|_| evidence::hold(&forward.correspondences))
            .and_then(|held| {
                evidence::left_out_drift(
                    &self.moving_seat,
                    fixed,
                    start.pose,
                    held.centre,
                    &Schedule {
                        meet,
                        reaches: &[tightest],
                        rounds: LEFT_OUT_ROUNDS,
                        stop: &|| self.seating_ended(),
                    },
                )
            });
        match drift {
            Some(drift) => {
                found.jackknife_mm_deg = Metric::Measured(drift);
                found.jackknife_complete = true;
            }
            None => found.jackknife_mm_deg = Metric::Missing(MissingReason::NoSupport),
        }
        found
    }

    /// Order the poses by score, drop a pose without a small final step that lies
    /// in the basin of a better pose with the same facing sign, and record each
    /// pose's lead over its best rival.
    fn rank(&self, starts: &[Start], found: Vec<SeatedPose>, behind: f64) -> Vec<SeatedPose> {
        let stopped = self.ended().is_some();
        let scores: Vec<f64> = found
            .iter()
            .map(|found| match found.evidence.score {
                Metric::Measured(score) => score,
                Metric::Missing(_) => 0.,
            })
            .collect();
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
        let mut kept: Vec<usize> = Vec::new();
        for &index in &order {
            let again = starts[index].termination != RefinementTermination::StepSmall
                && kept.iter().any(|&better| {
                    starts[better].sign.to_bits() == starts[index].sign.to_bits()
                        && apart(
                            &starts[better].pose,
                            &starts[index].pose,
                            &self.moving_coarse,
                        ) < SAME_BASIN_MM
                });
            if !again {
                kept.push(index);
            }
        }
        let mut found: Vec<Option<SeatedPose>> = found.into_iter().map(Some).collect();
        let mut ranked = Vec::with_capacity(kept.len());
        for (rank, &index) in kept.iter().enumerate() {
            let Some(mut pose) = found[index].take() else {
                continue;
            };
            let rival = kept
                .iter()
                .enumerate()
                .find(|&(other, _)| other != rank)
                .map_or(0., |(_, &other)| scores[other])
                .max(behind);
            let evidence = &mut pose.evidence;
            if scores[index] > 0. {
                evidence.rival_gap =
                    Metric::Measured(((scores[index] - rival) / scores[index]).max(0.));
            }
            evidence.rival_probes_complete = !stopped;
            evidence.verification_complete =
                !stopped && evidence.holdout_complete && evidence.jackknife_complete;
            ranked.push(pose);
        }
        ranked
    }
}

/// Fine and coarse cloud spacings in millimeters from the two eligible areas.
fn spacings(areas: [f64; 2]) -> [f64; 2] {
    let spacing = |area: f64, points: f64| (area * POINTS_PER_CELL / points).sqrt();
    let (smaller, larger) = (areas[0].min(areas[1]), areas[0].max(areas[1]));
    let fine = FINE_MM.max(spacing(larger, FINE_POINTS));
    let coarse = spacing(smaller, COARSE_POINTS)
        .clamp(COARSE_RANGE[0], COARSE_RANGE[1])
        .max(spacing(larger, COARSE_MAX_POINTS))
        .max(fine * 1.5);
    [fine, coarse]
}

/// Search for the poses that bring `input.moving` onto `input.fixed`.
pub(crate) fn register(
    input: &AlignmentInput<'_>,
    settings: &SearchSettings,
    control: &SearchControl,
) -> SearchResult {
    let began = Instant::now();
    let (moving_area, _) = surface::area_and_centre(input.moving);
    let (fixed_area, origin) = surface::area_and_centre(input.fixed);
    let mut out = SearchResult {
        areas: [moving_area, fixed_area],
        ..SearchResult::default()
    };
    if !(solve::positive(moving_area) && solve::positive(fixed_area)) {
        out.stopped = Some(Completion::NoUsableSurface);
        return out;
    }
    let [fine_mm, coarse_mm] = spacings(out.areas);
    let layout = Layout {
        origin,
        fine_mm,
        coarse_mm,
    };
    let (moving, fixed) = rayon::join(
        || ReadScan::read(input.moving, &layout, control.surface_control(settings)),
        || ReadScan::read(input.fixed, &layout, control.surface_control(settings)),
    );
    out.omitted = [moving.omitted, fixed.omitted];
    out.areas = [moving.area, fixed.area];
    out.coherent = [moving.coherent(), fixed.coherent()];
    trace_stage(
        "surfaces",
        began,
        format_args!(
            "fine_mm={fine_mm:.3} coarse_mm={coarse_mm:.3} moving={}/{} fixed={}/{} coherent={:?}",
            moving.fine.points.len(),
            moving.coarse.points.len(),
            fixed.fine.points.len(),
            fixed.coarse.points.len(),
            out.coherent
        ),
    );
    let search = Search {
        settings,
        control,
        began,
        layout,
        moving_coarse: surface::probes(&moving.coarse, COARSE_PROBES),
        fixed_coarse: surface::probes(&fixed.coarse, COARSE_PROBES),
        moving_seat: surface::probes(&moving.fine, SEAT_PROBES),
        moving_read: surface::probes(&moving.fine, READ_PROBES),
        fixed_read: surface::probes(&fixed.fine, READ_PROBES),
        moving,
        fixed,
    };
    if let Some(done) = search.ended() {
        out.stopped = Some(done);
        return out;
    }
    let mut starts = search.starts(input, &mut out);
    out.rounds += search.seat_coarse(&mut starts);
    trace_stage("coarse", began, format_args!("kept={}", starts.len()));
    let (rounds, behind) = search.seat_fine(&mut starts);
    out.rounds += rounds;
    trace_stage("fine", began, format_args!("kept={}", starts.len()));
    out.rounds += search.seat_exact(&mut starts);
    trace_stage("exact", began, format_args!("rounds={}", out.rounds));
    let found: Vec<SeatedPose> = starts
        .iter()
        .map(|start| SeatedPose {
            pose: search.to_world(start.pose),
            origin: start.origin,
            proposal: start.proposal,
            evidence: search.evidence(start),
            termination: start.termination,
        })
        .collect();
    out.found = search.rank(&starts, found, behind);
    out.stopped = search.ended();
    trace_stage("evidence", began, format_args!("found={}", out.found.len()));
    out
}

#[cfg(test)]
mod tests {
    use super::spacings;

    #[test]
    fn cloud_spacings_follow_the_areas() {
        assert_eq!(spacings([4_000., 5_000.]), [0.3, 1.]);
        let [fine, coarse] = spacings([400., 5_000.]);
        assert!((fine - 0.3).abs() < 1e-12);
        assert!((0.5..0.95).contains(&coarse), "{coarse}");
        let [fine, coarse] = spacings([200_000., 200_000.]);
        assert!(fine > 0.9 && coarse > fine, "{fine} {coarse}");
    }

    #[test]
    fn a_tiny_surface_keeps_the_coarse_spacing_floor() {
        assert_eq!(spacings([10., 20.]), [0.3, 0.5]);
    }
}
