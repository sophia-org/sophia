// Seeded random client behaviour against the admission quarantine (t407).
//
// The overflow that ended sessions needed nothing unusual, only an order of
// ordinary events nobody had written a test for. This drives events a client
// can cause, in random order, and checks what must hold after every one.
// shortcut: no layout commits, so release is only by pressure or removal;
// extend with commits when a failure in that path is suspected.

fn random_admission_run(seed: u64) {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };
    let windows = (0..6_u32)
        .map(|index| SurfaceId::new(200 + index, 1))
        .collect::<Vec<_>>();
    let mut layout = PersistentLiveLayout::default();
    layout.begin_authority_run();
    let mut run = Vec::new();
    let mut answered = BTreeSet::new();
    let mut transaction = 0_u64;
    for step in 0..800 {
        let surface = windows[next(windows.len() as u64) as usize];
        transaction += 1;
        let batch = match next(16) {
            0 => Some(backing_draw(
                surface,
                transaction,
                transaction,
                7,
                true,
                true,
            )),
            1..=6 => Some(backing_draw(
                surface,
                transaction,
                transaction,
                9,
                false,
                false,
            )),
            7 => Some(backing_draw(
                surface,
                transaction,
                transaction,
                5,
                true,
                false,
            )),
            8..=12 => Some(waiting_present(surface, transaction)),
            13 | 14 => {
                // One client transaction presenting to two windows.
                let other = windows[next(windows.len() as u64) as usize];
                let mut shared = waiting_present(surface, transaction);
                if other != surface {
                    let second = waiting_present(other, transaction);
                    shared.transactions.extend(second.transactions);
                    shared
                        .present_submissions
                        .extend(second.present_submissions);
                }
                Some(shared)
            }
            _ => {
                layout.remove_surfaces(&[surface]);
                None
            }
        };
        if let Some(batch) = batch {
            let observation = layout.observe_authority_batch(&batch);
            assert_eq!(
                observation.admission_group_error, None,
                "seed {seed} step {step}: a client event was fatal"
            );
            run.push(batch);
        }
        assert!(
            layout.pre_admission_groups.len() <= crate::live_session::PRE_ADMISSION_GROUP_CAPACITY,
            "seed {seed} step {step}: queue past its bound"
        );
        for window in &windows {
            let held = layout
                .pre_admission_groups
                .iter()
                .filter(|group| group.contains_surface(*window))
                .count();
            assert!(
                held <= crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY,
                "seed {seed} step {step}: one window holds {held}"
            );
        }
        // A run ends: everything observed in it is projected, then forgotten.
        if next(8) == 0 || step == 799 {
            if step == 799 {
                layout.remove_surfaces(&windows);
            }
            for batch in run.drain(..) {
                let (_, released) = layout.projected_batch(&batch);
                for group in released {
                    assert!(
                        answered.insert(group.transaction),
                        "seed {seed} step {step}: a Present was answered twice"
                    );
                }
            }
            layout.begin_authority_run();
        }
    }
    assert!(
        layout.pre_admission_groups.is_empty(),
        "seed {seed}: queue not empty at the end"
    );
    layout
        .request_pressure_withdrawals(&mut crate::session_control::SessionControlQueue::default());
    assert!(
        layout.pressure_withdrawals.is_empty(),
        "seed {seed}: a withdrawal is left over"
    );
}

#[test]
fn random_client_behaviour_never_ends_the_session_or_outgrows_the_quarantine() {
    for seed in 1..=100 {
        random_admission_run(seed);
    }
}
