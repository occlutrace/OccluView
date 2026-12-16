//! Registration pipeline: propose starts, seat each, and rank the poses by evidence.

use std::time::Instant;

use super::evidence;
use super::seat;
use super::seat::{seat, Meet, Probe, Schedule, Target};
use super::solve;
use super::starts;
use super::starts::{apart, shortlist, Described, Start, Starts};
use super::surface::{self, Layout, ReadScan};
use super::{SearchResult, SeatedPose};
use crate::{
    AlignmentInput, CandidateEvidence, Completion, Metric, MissingReason, NormalPolicy,
    RefinementTermination, Rigid, SearchControl, SearchProfile, SearchSettings, SeedOrigin,
};

const FINE_MM: f64 = 0.3;

const FINE_POINTS: f64 = 300_000.;

const COARSE_POINTS: f64 = 3_000.;

const COARSE_RANGE: [f64; 2] = [0.5, 1.];

const COARSE_MAX_POINTS: f64 = 9_000.;

const POINTS_PER_CELL: f64 = 1.5;

const COARSE_KEPT: usize = 8;

const FINE_KEPT: usize = 5;

/// Seating reaches for the coarse stage, in coarse spacings.
const COARSE_REACH: [f64; 3] = [3., 2., 1.5];

const FINE_REACH: [f64; 2] = [1.2, 0.6];

/// Reaches for exact seating and the exact drift measure, in millimeters.
const EXACT_REACH: [f64; 2] = [0.4, 0.25];

const ROUNDS: u32 = 12;

const COARSE_ROUNDS: u32 = 8;

const ROUGH_FACING: f64 = 0.3;

const COARSE_PROBES: usize = 4_000;

const SEAT_PROBES: usize = 6_000;

const READ_PROBES: usize = 20_000;

const RIVAL_SHARE: f64 = 0.25;

const SAME_COARSE: f64 = 1.;

const SAME_MM: f64 = 0.25;

/// Basin merge distance in millimeters for poses whose termination is not `StepSmall`.
const SAME_BASIN_MM: f64 = 1.;

const SIZE_REACH: f64 = 2.;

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

    fn to_work(&self, pose: Rigid) -> Rigid {
        let origin = self.layout.origin;
        Rigid::new(
            pose.rotation,
            pose.rotation * origin + pose.translation - origin,
        )
    }

    fn to_world(&self, pose: Rigid) -> Rigid {
        let origin = self.layout.origin;
        Rigid::new(
            pose.rotation,
            pose.translation + origin - pose.rotation * origin,
        )
    }

    /// Every motion to try: seeds, landmarks, and unless local the surface suggestions.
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
                if stop() {
                    break;
                }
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
                if stop() {
                    break;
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
            if self.ended().is_some() {
                break;
            }
            rounds += self.seat_on(
                start,
                &self.moving_coarse,
                &self.fixed.coarse,
                (&reaches, COARSE_ROUNDS, ROUGH_FACING),
            );
            if self.ended().is_some() {
                break;
            }
            start.support = self.coarse_support(start, COARSE_REACH[2]);
        }
        shortlist(starts, &self.moving_coarse, same, FINE_KEPT);
        rounds
    }

    /// Seat and shortlist on fine clouds; returns rounds taken and the best support
    /// among shortlist starts dropped by the rival share filter.
    fn seat_fine(&self, starts: &mut Vec<Start>) -> (u64, f64) {
        let reaches = self.fine_reaches();
        let mut rounds = 0;
        for start in starts.iter_mut() {
            if self.ended().is_some() {
                break;
            }
            rounds += self.seat_on(
                start,
                &self.moving_seat,
                &self.fixed.fine,
                (&reaches, ROUNDS, evidence::FACING),
            );
            if self.ended().is_some() {
                break;
            }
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

    fn seat_exact(&self, starts: &mut [Start]) -> u64 {
        let Some(target) = self.fixed.indexed() else {
            return 0;
        };
        let mut rounds = 0;
        for start in starts {
            if self.ended().is_some() {
                break;
            }
            rounds += self.seat_on(
                start,
                &self.moving_seat,
                &target,
                (&EXACT_REACH, ROUNDS, evidence::FACING),
            );
        }
        rounds
    }

    fn evidence(&self, start: &Start) -> CandidateEvidence {
        if self.ended().is_some() {
            return CandidateEvidence {
                original_surface_exact: [
                    self.moving.indexed().is_some(),
                    self.fixed.indexed().is_some(),
                ],
                ..CandidateEvidence::default()
            };
        }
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
        found.original_surface_exact = [
            self.moving.indexed().is_some(),
            self.fixed.indexed().is_some(),
        ];
        found
    }

    fn fine_reaches(&self) -> [f64; 2] {
        FINE_REACH.map(|reach| reach.max(self.layout.fine_mm * 2.))
    }

    fn cloud_reach(&self) -> f64 {
        self.fine_reaches()[1]
    }

    /// Read one pose both ways and measure leave-out drift at `tightest`, the seating reach in mm.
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

    /// Order by score, drop duplicate basins, and record rival gap and completeness.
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
            let in_basin = starts[index].termination != RefinementTermination::StepSmall
                && kept.iter().any(|&better| {
                    starts[better].sign.to_bits() == starts[index].sign.to_bits()
                        && apart(
                            &starts[better].pose,
                            &starts[index].pose,
                            &self.moving_coarse,
                        ) < SAME_BASIN_MM
                });
            if !in_basin {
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

/// Search for poses bringing `input.moving` onto `input.fixed`; `found` is best first,
/// `stopped` is the early-end reason, or `None` when the search completed.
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
    if let Some(done) = control.checkpoint(settings.wall_limit) {
        out.stopped = Some(done);
        return out;
    }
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
    if !(solve::positive(out.areas[0]) && solve::positive(out.areas[1])) {
        out.stopped = Some(Completion::NoUsableSurface);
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
    use crate::{
        search_alignment, AlignmentInput, CancelFlag, Completion, MeshInput, Rigid, SearchControl,
        SearchSettings, Soup,
    };
    use glam::DAffine3;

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

    #[test]
    fn triangles_below_the_area_floor_report_no_usable_surface() {
        let positions = [0.0_f32, 0.0, 0.0, 1.0e-7, 0.0, 0.0, 0.0, 1.0e-7, 0.0];
        let indices = [0_u32, 1, 2];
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
            seeds: &[Rigid::IDENTITY],
        };
        let result = search_alignment(
            &input,
            &SearchSettings::default(),
            &SearchControl::new(CancelFlag::new(), std::time::Duration::from_secs(10)),
        )
        .expect("finite input");
        assert_eq!(result.completion, Completion::NoUsableSurface);
        assert_eq!(result.candidates[0].pose, Rigid::IDENTITY);
    }
}
