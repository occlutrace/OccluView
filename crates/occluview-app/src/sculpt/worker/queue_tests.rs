use super::*;

#[test]
fn a_full_stroke_backlog_refuses_the_new_dab_and_keeps_the_earlier_ones() {
    let queue = SculptCommandQueue::new();
    let stroke = dab();
    for _ in 0..MAX_RAY_STEPS_PER_STROKE {
        assert!(queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE));
    }
    assert!(
        !queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE),
        "a full stroke backlog refuses the new dab"
    );
    let state = queue.state.lock().expect("queue state");
    let queued = state
        .commands
        .iter()
        .filter(|command| matches!(command, SculptCommand::Apply { .. }))
        .count();
    assert_eq!(
        queued, MAX_RAY_STEPS_PER_STROKE,
        "a refused dab must not evict a queued one"
    );
}

#[test]
fn ray_queue_preserves_parameters_and_a_path_break_between_samples() {
    let queue = SculptCommandQueue::new();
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
fn preserve_skirt_is_a_captured_parameter_and_prevents_cross_modifier_coalescing() {
    let queue = SculptCommandQueue::new();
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
    assert_eq!(samples, vec![(0.0, false), (1.0, false), (3.0, true)]);
}

#[test]
fn repeated_held_samples_at_one_ray_coalesce_without_preadding_dose() {
    let queue = SculptCommandQueue::new();
    let first = ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE);
    let held = ray_step(0.0, BrushMode::Add, 1.0, DabDose::dwell(30.0));
    let mut latest_held = held.clone();
    latest_held.origin[0] = 0.0005;

    assert!(queue.push_ray_step(first));
    assert!(queue.push_ray_step(held));
    assert!(queue.push_ray_step(latest_held.clone()));

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), 2);
    assert!(matches!(
        state.commands.back(),
        Some(SculptCommand::RayStep { step, first: false, .. })
            if step.hold && step.origin[0] == 0.0005
    ));
}

#[test]
fn full_ray_backlog_refuses_a_changed_sample_without_replacing_the_tail() {
    let queue = SculptCommandQueue::new();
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
    let queue = SculptCommandQueue::new();
    let stroke = dab();
    for _ in 0..31 {
        assert!(queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE));
        assert!(queue.push_finish());
    }
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(
        !queue.push_break_path(),
        "the last slot stays reserved for Finish"
    );
    assert!(queue.next_command().is_some(), "one older command has drained");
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
    let queue = SculptCommandQueue::new();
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
fn full_queue_still_coalesces_a_compatible_latest_travel_sample() {
    let queue = SculptCommandQueue::new();
    assert!(queue.push_prime_wall_region(DVec3::ZERO, 1.0, 1));
    let stroke = dab();
    for _ in 0..12 {
        for _ in 0..MAX_RAY_STEPS_PER_STROKE {
            assert!(queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE));
        }
        assert!(queue.push_finish());
    }
    assert!(queue.push_ray_step(ray_step(0.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    assert!(queue.push_ray_step(ray_step(1.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));
    {
        let state = queue.state.lock().expect("queue state");
        assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS - 1);
    }
    assert!(queue.push_ray_step(ray_step(2.0, BrushMode::Add, 1.0, DabDose::FULL_DOSE)));

    let state = queue.state.lock().expect("queue state");
    assert_eq!(state.commands.len(), MAX_QUEUED_COMMANDS - 1);
    assert!(matches!(
        state.commands.back(),
        Some(SculptCommand::RayStep { step, first: false, .. }) if step.origin[0] == 2.0
    ));
}

#[test]
fn a_full_queue_retires_only_the_finishing_strokes_own_dab() {
    let queue = SculptCommandQueue::new();
    let stroke = dab();
    for _ in 0..13 {
        for _ in 0..MAX_RAY_STEPS_PER_STROKE {
            let _ = queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE);
        }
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
            |command| matches!(command, SculptCommand::Apply { stroke_id, .. } if *stroke_id == 1),
        )
        .count();
    assert_eq!(
        first_stroke, MAX_RAY_STEPS_PER_STROKE,
        "admitting one stroke's end must not retire an older stroke's dab"
    );
}

#[test]
fn the_command_queue_stays_bounded_under_sustained_strokes() {
    let queue = SculptCommandQueue::new();
    let stroke = dab();
    for _ in 0..32 {
        for _ in 0..MAX_RAY_STEPS_PER_STROKE {
            let _ = queue.push_apply(stroke, BrushMode::Add, SculptTip::Ball, None, DabDose::FULL_DOSE);
        }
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
    let queue = SculptCommandQueue::new();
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
