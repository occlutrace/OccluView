use super::evidence;
use super::seat;
use super::seat::{seat, Meet, Probe, Schedule, Target};
use super::starts;
use super::solve;
use super::starts::{apart, shortlist, Described, Start, Starts};
use super::surface::{self, Layout, ReadScan};
use super::{SeatedPose, SearchResult};
use crate::{
    AlignmentInput, CandidateEvidence, Completion, Metric, MissingReason, NormalPolicy,
    RefinementTermination, Rigid, SearchControl, SearchProfile, SearchSettings, SeedOrigin,
};
use std::time::Instant;

/// Spacing of the fine clouds, in millimetres, and the most points one may
/// have; a larger surface gets a wider spacing.
const FINE_MM: f64 = 0.3;
const FINE_POINTS: f64 = 300_000.;
/// The coarse clouds give the smaller surface about this many points, within
/// these spacings, and the larger surface at most `COARSE_MOST` points.
const COARSE_POINTS: f64 = 3_000.;
const COARSE_RANGE: [f64; 2] = [0.5, 1.];
const COARSE_MAX_POINTS: f64 = 9_000.;
/// Points a cloud gives per square spacing of surface area.
const POINTS_PER_CELL: f64 = 1.5;
/// Motions seated on the coarse clouds and on the fine clouds.
const COARSE_KEPT: usize = 8;
const FINE_KEPT: usize = 5;
/// Reaches of the coarse seating, in coarse spacings, and of the later ones
/// in millimetres; a cloud answers evenly down to twice its spacing.
const COARSE_REACH: [f64; 3] = [3., 2., 1.5];
const FINE_REACH: [f64; 2] = [1.2, 0.6];
const EXACT_REACH: [f64; 2] = [0.4, 0.25];
const ROUNDS: u32 = 12;
const COARSE_ROUNDS: u32 = 8;
/// Least cosine between paired normals while the pose is still rough.
const ROUGH_FACING: f64 = 0.3;
/// Probes that rank and seat a pose on the coarse clouds, probes that seat it
/// on the fine clouds and the triangles, and probes that read its evidence.
const COARSE_PROBES: usize = 4_000;
const SEAT_PROBES: usize = 6_000;
const READ_PROBES: usize = 20_000;
/// Share of the best pose's support a rival needs to be seated further.
const RIVAL_SHARE: f64 = 0.25;
/// Two coarse-cloud poses this far apart, root mean square, are one answer, in coarse spacings.
const SAME_COARSE: f64 = 1.;
/// Two seated poses this far apart, root mean square, are one answer, in millimetres.
const SAME_MM: f64 = 0.25;
/// A pose this near a better one whose seating ran out of rounds lies in its basin, in millimetres.
const SAME_BASIN_MM: f64 = 1.;
/// Reach within which the two surfaces are compared for size.
const SIZE_REACH: f64 = 2.;
/// Rounds of each seating with one part of the surface left out.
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

    /// The end of the search as a seating reports it.
    fn seating_ended(&self) -> Option<RefinementTermination> {
        self.ended().map(|done| {
            if done == Completion::Cancelled {
                RefinementTermination::Cancelled
            } else {
                RefinementTermination::Deadline
            }
        })
    }

    /// A correction of the authored placement as a pose of the work frame,
    /// and back; the two differ by the origin only.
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

    /// Every motion to try: the given ones for each facing, then, unless the
    /// search is local, the ones the surfaces suggest.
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

    /// Common area under a start's pose, both ways, each place counted less
    /// the farther it stands off.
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

    /// Seat one start and keep where and how it ended; the rounds it took.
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

    /// Coarse clouds: rank every motion, seat the best, rank again.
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

    /// Fine clouds: seat, rank, and leave behind the rivals that are far
    /// behind the best. Returns the rounds taken and the support of the best
    /// rival left behind, which still bounds how far ahead the best pose is.
    fn seat_fine(&self, starts: &mut Vec<Start>) -> (u64, f64) {
        let reaches = FINE_REACH.map(|reach| reach.max(self.layout.fine_mm * 2.));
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

    /// The triangles themselves, when the fixed scan's were indexed.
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

    /// What a seated pose is worth, read on the triangles of each scan when
    /// they were indexed and on its fine cloud otherwise.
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

    /// The narrowest reach at which a fine cloud still answers evenly.
    fn cloud_reach(&self) -> f64 {
        FINE_REACH[1].max(self.layout.fine_mm * 2.)
    }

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
        // A reading probe seated the pose when the seating took the same
        // point of the fine cloud.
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
        let mut found = evidence::combine_readings(&forward, &backward, [self.moving.area, self.fixed.area]);
        if let Some(trend) =
            evidence::size_trend(&self.moving_seat, fixed, start.pose, SIZE_REACH, meet)
        {
            found.size_trend = Metric::Measured(trend);
        }
        // A pose without enough tight common surface stays Weak whatever its
        // stability, so that is not measured for it.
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

    /// Order the poses by score, fold a pose whose seating ran out of rounds
    /// beside a better pose into that pose, and tell each pose how far ahead
    /// of its best rival it is. `behind` is the support of the best rival
    /// that was left behind before the evidence was read.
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

/// Spacings of the fine and the coarse clouds for surfaces of these areas.
pub(super) fn spacings(areas: [f64; 2]) -> [f64; 2] {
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
    let regions = settings.reference_regions;
    let (moving_area, _) = surface::area_and_centre(input.moving, regions);
    let (fixed_area, origin) = surface::area_and_centre(input.fixed, regions);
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
        regions,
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
