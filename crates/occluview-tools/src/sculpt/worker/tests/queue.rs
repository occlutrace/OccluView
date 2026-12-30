//! Tests for sculpt worker queue bounds, ordering and stroke state.

use super::ray_step;
use super::*;
use crate::sculpt::kernel::test_support::DabDose;

/// Bounds small enough to reach; the queue of a session holds far more.
const MAX_RAY_STEPS_PER_STROKE: usize = 4;
const MAX_QUEUED_COMMANDS: usize = 64;

fn bounded_queue() -> SculptCommandQueue {
    SculptCommandQueue::with_limits(MAX_RAY_STEPS_PER_STROKE, MAX_QUEUED_COMMANDS)
}

fn push_ray_stroke(queue: &SculptCommandQueue) -> bool {
    [0.0, 1.0, 2.0, 3.0]
        .into_iter()
        .all(|x| queue.push_ray_step(ray_step(x, BrushMode::Add, 1.0, DabDose::dwell(0.0))))
}

#[test]
fn a_paused_test_worker_holds_commands_and_resumes_after_unpause() {
    let mesh = quad_mesh(Some("paused-worker")).expect("test mesh");
    let worker = SculptWorker::spawn_for_tests(session_for(&mesh));
    worker.set_queue_paused_for_tests(true);
    assert!(
        worker.wait_until_paused_for_tests(Duration::from_secs(2)),
        "the worker must block in the paused queue wait"
    );
    assert!(worker.try_apply(dab(), BrushMode::Add));
    assert_eq!(
        worker.queued_input_trace_for_tests().len(),
        1,
        "a paused worker leaves the submitted command queued"
    );
    worker.set_queue_paused_for_tests(false);
    assert!(
        worker.wait_until_idle(Duration::from_secs(2)),
        "unpausing must wake the worker and drain the queue"
    );
    assert!(worker.queued_input_trace_for_tests().is_empty());
}

#[test]
fn a_full_stroke_backlog_refuses_the_new_dab_and_keeps_the_earlier_ones() {
    let queue = bounded_queue();
    for x in [0.0, 1.0, 2.0, 3.0] {
        assert!(queue.push_ray_step(ray_step(x, BrushMode::Add, 1.0, DabDose::dwell(0.0),)));
    }
    assert!(
        !queue.push_ray_step(ray_step(4.0, BrushMode::Add, 1.0, DabDose::dwell(0.0),)),
        "a full stroke backlog refuses the new dab"
    );
    let state = queue.state.lock().expect("queue state");
    let queued = state
        .commands
        .iter()
        .filter(|command| matches!(command, SculptCommand::RayStep { .. }))
        .count();
    assert_eq!(
        queued, MAX_RAY_STEPS_PER_STROKE,
        "a refused dab must not evict a queued one"
    );
}

#[test]
fn ray_queue_preserves_parameters_and_a_path_break_between_samples() {
    let queue = bounded_queue();
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_break_path());
    assert!(queue.push_ray_step(ray_step(2.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_finish());

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), 5);
    let mut commands = state.commands.iter();
    assert!(matches!(
        commands.next(),
        Some(SculptCommand::RayStep { step, first: true, .. }) if step.origin[0] == 0.0
    ));
    assert!(matches!(
        commands.next(),
        Some(SculptCommand::RayStep { step, first: false, .. }) if step.origin[0] == 1.0
    ));
    assert!(matches!(
        commands.next(),
        Some(SculptCommand::BreakPath { .. })
    ));
    assert!(matches!(
        commands.next(),
        Some(SculptCommand::RayStep { step, first: false, .. }) if step.origin[0] == 2.0
    ));
    assert!(matches!(commands.next(), Some(SculptCommand::Finish)));
}

#[test]
fn preserve_skirt_is_a_captured_parameter_of_every_sample() {
    let queue = bounded_queue();
    let first = ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE);
    let plain_add = ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE);
    let mut add = ray_step(2.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE);
    add.preserve_skirt = true;
    let mut latest_add = add.clone();
    latest_add.origin[0] = 3.0;

    assert!(queue.push_ray_step(first));
    assert!(queue.push_ray_step(plain_add));
    assert!(queue.push_ray_step(add));
    assert!(queue.push_ray_step(latest_add));
    let state = queue.state.lock().expect("queue state");
    let samples = state
        .commands
        .iter()
        .filter_map(|command| match command {
            SculptCommand::RayStep { step, .. } => Some((step.origin[0], step.preserve_skirt)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        samples,
        vec![(0.0, false), (1.0, false), (2.0, true), (3.0, true)]
    );
}

#[test]
fn every_held_sample_waits_for_the_worker_to_dose_it() {
    let queue = bounded_queue();
    let first = ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE);
    let held = ray_step(0.0, BrushMode::Add, 1.0, DabDose::dwell(30.0));
    let mut latest_held = held.clone();
    latest_held.origin[0] = 0.0005;

    assert!(queue.push_ray_step(first));
    assert!(queue.push_ray_step(held));
    assert!(queue.push_ray_step(latest_held));

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), 3);
    assert!(matches!(
        state.commands.back(),
        Some(SculptCommand::RayStep { step, first: false, .. })
            if step.hold && step.origin[0] == 0.0005
    ));
}

#[test]
fn a_whole_path_waits_for_a_busy_worker() {
    let queue = SculptCommandQueue::new();
    for x in 0..1000_u16 {
        assert!(queue.push_ray_step(ray_step(
            f32::from(x),
            BrushMode::Add,
            1.0,
            DabDose::FULL_DOSE
        )));
    }
    let state = queue.state.lock().expect("queue state");
    let kept: Vec<f32> = state
        .commands
        .iter()
        .filter_map(|command| match command {
            SculptCommand::RayStep { step, .. } => Some(step.origin[0]),
            _ => None,
        })
        .collect();
    assert_eq!(kept, (0..1000_u16).map(f32::from).collect::<Vec<_>>());
}

#[test]
fn full_ray_backlog_refuses_a_changed_sample_without_replacing_the_tail() {
    let queue = bounded_queue();
    for (x, mode) in [
        (0.0, BrushMode::Add),
        (1.0, BrushMode::Remove),
        (2.0, BrushMode::Smooth),
        (3.0, BrushMode::Relax),
    ] {
        assert!(queue.push_ray_step(ray_step(x, mode, 1.0, DabDose::FULL_DOSE)));
    }
    assert!(
        !queue.push_ray_step(ray_step(4.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)),
        "a changed-mode endpoint must wait when the per-stroke queue is full"
    );

    let state = queue.state.lock().expect("queue state");
    let samples = state
        .commands
        .iter()
        .filter_map(|command| match command {
            SculptCommand::RayStep { step, .. } => Some((step.origin[0], step.mode)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        samples,
        vec![
            (0.0, BrushMode::Add),
            (1.0, BrushMode::Remove),
            (2.0, BrushMode::Smooth),
            (3.0, BrushMode::Relax),
        ],
        "refusal leaves all previously accepted modifier boundaries intact"
    );
}

#[test]
fn a_path_break_refused_by_queue_pressure_can_be_retried_after_one_command_drains() {
    let queue = bounded_queue();
    for _ in 0..31 {
        assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::dwell(0.0),)));
        assert!(queue.push_finish());
    }
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(
        !queue.push_break_path(),
        "the last slot stays reserved for Finish"
    );
    assert!(
        queue.next_command().is_some(),
        "one older command has drained"
    );
    assert!(
        queue.push_break_path(),
        "the caller can retry the break in order"
    );

    let state = queue.state.lock().expect("queue state");
    assert!(matches!(
        state.commands.back(),
        Some(SculptCommand::BreakPath { .. })
    ));
    assert!(matches!(
        state.commands.iter().find(|command| matches!(command, SculptCommand::RayStep { .. })),
        Some(SculptCommand::RayStep { step, first: true, .. }) if step.origin[0] == 0.0
    ));
}

#[test]
fn queued_samples_with_changed_brush_mode_or_radius_are_not_coalesced() {
    let queue = bounded_queue();
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(2.0, BrushMode::Remove, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(3.0, BrushMode::Remove, 2.0, DabDose::FULL_DOSE)));

    let state = queue.state.lock().expect("queue state");
    let samples = state
        .commands
        .iter()
        .filter_map(|command| match command {
            SculptCommand::RayStep { step, .. } => {
                Some((step.origin[0], step.mode, step.radius_mm))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        samples,
        vec![
            (0.0, BrushMode::Add, 1.0),
            (1.0, BrushMode::Add, 1.0),
            (2.0, BrushMode::Remove, 1.0),
            (3.0, BrushMode::Remove, 2.0),
        ]
    );
}

#[test]
fn a_full_queue_refuses_a_travel_sample_and_keeps_the_path() {
    let queue = bounded_queue();
    assert!(queue.push_prime_wall_region(DVec3::ZERO, 1.0, 1));
    for _ in 0..12 {
        assert!(push_ray_stroke(&queue));
        assert!(queue.push_finish());
    }
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    {
        let state = queue.state.lock().expect("queue state");
        assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS - 1);
    }
    assert!(!queue.push_ray_step(ray_step(2.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS - 1);
    assert!(matches!(
        state.commands.back(),
        Some(SculptCommand::RayStep { step, first: false, .. }) if step.origin[0] == 1.0
    ));
}

#[test]
fn a_queued_wall_prime_is_replaced_in_place_and_an_open_stroke_refuses_a_new_one() {
    let queue = bounded_queue();
    assert!(queue.push_prime_wall_region(DVec3::ZERO, 1.0, 8));
    assert!(queue.push_prime_wall_region(DVec3::new(2.0, 0.0, 0.0), 2.0, 16));
    {
        let state = queue.state.lock().expect("queue state");
        assert_eq!(state.commands.len(), 1, "a warm-up occupies one slot");
        assert!(matches!(
            state.commands.front(),
            Some(SculptCommand::PrimeWallRegion { center, radius_mm, budget })
                if *center == DVec3::new(2.0, 0.0, 0.0) && *radius_mm == 2.0 && *budget == 16
        ));
    }

    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(
        !queue.push_prime_wall_region(DVec3::ZERO, 1.0, 8),
        "an open stroke must refuse a warm-up"
    );
}

#[test]
fn a_full_queue_retires_only_the_finishing_strokes_own_dab() {
    let queue = bounded_queue();
    for _ in 0..13 {
        let _ = push_ray_stroke(&queue);
        assert!(
            queue.push_finish(),
            "a stroke end is admitted while the queue has room"
        );
    }

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS);
    let first_stroke = state
        .commands
        .iter()
        .filter(
            |command| matches!(command, SculptCommand::RayStep { stroke_id, .. } if *stroke_id == 1),
        )
        .count();
    assert_eq!(
        first_stroke, MAX_RAY_STEPS_PER_STROKE,
        "admitting one stroke's end must not retire an older stroke's dab"
    );
}

#[test]
fn the_command_queue_stays_bounded_under_sustained_strokes() {
    let queue = bounded_queue();
    for _ in 0..32 {
        let _ = push_ray_stroke(&queue);
        let admitted = queue.push_finish();
        let state = queue.state.lock().expect("queue state");
        assert!(
            state.commands.len() <= MAX_QUEUED_COMMANDS,
            "the command queue grew past its bound"
        );
        assert!(
            admitted || state.commands.len() == MAX_QUEUED_COMMANDS,
            "a stroke end is only refused by a queue that is actually full"
        );
    }
}

#[test]
fn a_rejected_new_ray_stroke_does_not_leave_a_phantom_open_stroke() {
    let queue = bounded_queue();
    let step = ray_step(1000.0, BrushMode::Add, 0.75, DabDose::FULL_DOSE);
    for _ in 0..(MAX_QUEUED_COMMANDS / 2) {
        assert!(
            queue.push_ray_step(step.clone()),
            "one ray opens the stroke"
        );
        assert!(queue.push_finish(), "the stroke boundary is queued");
    }

    assert!(
        !queue.push_ray_step(step),
        "a genuinely full queue must reject a new ray"
    );
    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS);
    assert!(
        state.open_stroke.is_none(),
        "a rejected ray must not claim the next stroke id"
    );
}

#[test]
fn shutdown_drops_queued_samples_and_refuses_new_pushes() {
    let queue = bounded_queue();
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    queue.shutdown();

    assert!(queue.is_idle(), "shutdown drops the queued sample");
    assert!(
        queue.next_command().is_none(),
        "a shut-down queue releases no command"
    );
    assert!(!queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(!queue.push_finish(), "shutdown refuses the finish marker");
}

#[test]
fn a_break_or_finish_with_no_open_stroke_is_accepted_without_queuing() {
    let queue = bounded_queue();
    assert!(queue.push_break_path());
    assert!(queue.push_finish());
    assert!(queue.is_idle());
}

#[test]
fn shutdown_refuses_break_and_warmup_push_requests() {
    let queue = bounded_queue();
    queue.shutdown();
    assert!(!queue.push_break_path());
    assert!(!queue.push_prime_wall_region(DVec3::ZERO, 1.0, 1));
}

#[test]
fn wall_warm_up_takes_the_last_free_queue_slot() {
    let queue = bounded_queue();
    for _ in 0..12 {
        assert!(push_ray_stroke(&queue));
        assert!(queue.push_finish());
    }
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_finish());
    {
        let state = queue.state.lock().expect("queue state");
        assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS - 1);
        assert!(state.open_stroke.is_none());
    }
    assert!(
        queue.push_prime_wall_region(DVec3::ZERO, 1.0, 8),
        "a warm-up must use the last free slot when no stroke is open"
    );
    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS);
}
