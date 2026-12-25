// A window that draws while it waits to be shown must not exhaust the
// quarantine it shares with every other window (t407).

const PRESSURE_SIZE: Size = Size {
    width: 4,
    height: 4,
};

fn pressure_geometry() -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: PRESSURE_SIZE.width,
        height: PRESSURE_SIZE.height,
    }
}

/// One core-X draw into a window's backing: a transaction and its pixels, with
/// no Present. `fill` is the byte the draw writes; a patch writes only row 0.
fn backing_draw(
    surface: SurfaceId,
    transaction: u64,
    generation: u64,
    fill: u8,
    replace: bool,
    request: bool,
) -> sophia_protocol::AuthorityObservedTransactionBatch {
    let geometry = pressure_geometry();
    let handle = u64::from(surface.index());
    let drawable = sophia_protocol::AuthorityLocalId::new(handle, 1);
    let transaction = TransactionId::from_raw(transaction);
    let mut batch = crate::live_session::wm_update_coordinator_batch(transaction);
    if request {
        batch
            .presentation_intents
            .push(sophia_protocol::SurfacePresentationIntent {
                surface,
                kind: sophia_protocol::SurfacePresentationIntentKind::Request,
                role: sophia_protocol::SurfacePresentationRole::PolicyManaged,
                surface_kind: sophia_protocol::LayoutNodeKind::Toplevel,
                placement_preference: sophia_protocol::SurfacePlacementPreference::Default,
                presentation_owner: None,
                stack_rank: 0,
                geometry,
                constraints: SurfaceConstraints {
                    min_size: None,
                    max_size: None,
                },
                generation: 1,
            });
    }
    batch.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction,
        authority: sophia_protocol::AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: geometry,
        presentation_extent: PRESSURE_SIZE,
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::CpuBuffer { handle },
            PRESSURE_SIZE,
        ),
        damage: Region::single(Rect {
            height: if replace { 4 } else { 1 },
            ..geometry
        }),
        readiness: sophia_protocol::SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
    });
    batch.cpu_buffer_updates.push(if replace {
        sophia_protocol::AuthorityCpuBufferUpdate::Replace(
            sophia_protocol::AuthorityCpuBufferSnapshot {
                handle,
                drawable,
                size: PRESSURE_SIZE,
                stride: 16,
                format: 0,
                generation,
                bytes: Arc::new(vec![fill; 64]),
            },
        )
    } else {
        sophia_protocol::AuthorityCpuBufferUpdate::PatchBatch(
            sophia_protocol::AuthorityCpuBufferPatchBatch {
                handle,
                drawable,
                size: PRESSURE_SIZE,
                stride: 16,
                format: 0,
                generation,
                patches: vec![sophia_protocol::AuthorityCpuBufferPatchRegion {
                    rect: Rect {
                        x: 0,
                        y: 0,
                        width: 4,
                        height: 1,
                    },
                    bytes: vec![fill; 16].into(),
                }],
            },
        )
    });
    batch
}

/// The pixels the queue would hand the renderer for `surface`, in order.
fn queued_backing(layout: &PersistentLiveLayout, surface: SurfaceId) -> Vec<u8> {
    let handle = u64::from(surface.index());
    let mut buffers = BTreeMap::new();
    for update in layout
        .pre_admission_groups
        .iter()
        .filter(|group| group.contains_surface(surface))
        .flat_map(|group| group.cpu_buffer_updates.iter())
    {
        update.apply_to(&mut buffers).unwrap();
    }
    buffers[&handle].bytes.to_vec()
}

#[test]
fn two_waiting_windows_can_keep_drawing_without_exhausting_the_quarantine() {
    let windows = [SurfaceId::new(21, 1), SurfaceId::new(22, 1)];
    let mut layout = PersistentLiveLayout::default();
    let mut transaction = 100;
    for surface in windows {
        transaction += 1;
        let first = backing_draw(surface, transaction, 1, 7, true, true);
        layout.observe_authority_batch(&first);
        assert!(layout.pressure_withdrawals.is_empty());
    }
    for draw in 0..200_u8 {
        for surface in windows {
            transaction += 1;
            let patch = backing_draw(
                surface,
                transaction,
                u64::from(draw) + 2,
                draw,
                false,
                false,
            );
            let observation = layout.observe_authority_batch(&patch);
            assert_eq!(observation.admission_group_error, None);
            assert!(
                layout.pressure_withdrawals.is_empty(),
                "draw {draw} overflowed"
            );
        }
    }

    // Each window holds its latest pixels once, not one entry per draw.
    assert!(layout.pre_admission_groups.len() <= 4);
    for surface in windows {
        let mut expected = vec![7; 64];
        expected[..16].fill(199);
        assert_eq!(queued_backing(&layout, surface), expected);
        // The newest draw is still the one admission would select.
        let selected = layout
            .selected_pre_admission_transaction(surface, PRESSURE_SIZE)
            .expect("the latest draw stays selectable");
        assert_eq!(
            selected.transaction,
            layout
                .pre_admission_groups
                .iter()
                .rfind(|group| group.contains_surface(surface))
                .unwrap()
                .transaction
        );
    }
}

#[test]
fn one_waiting_window_can_draw_past_the_old_queue_limit() {
    let surface = SurfaceId::new(23, 1);
    let mut layout = PersistentLiveLayout::default();
    layout.observe_authority_batch(&backing_draw(surface, 1, 1, 7, true, true));
    for draw in 0..300_u64 {
        let patch = backing_draw(surface, draw + 2, draw + 2, 9, false, false);
        layout.observe_authority_batch(&patch);
        assert!(layout.pressure_withdrawals.is_empty());
    }
    assert!(layout.pre_admission_groups.len() <= 2);
}

#[test]
fn a_draw_staged_by_the_pending_layout_keeps_its_own_group() {
    let surface = SurfaceId::new(24, 1);
    let mut layout = PersistentLiveLayout::default();
    let first = backing_draw(surface, 1, 1, 7, true, true);
    layout.observe_authority_batch(&first);
    // The pending layout will release exactly transaction 1 when it commits.
    layout.pending = Some(PendingLiveWmLayout {
        transaction: TransactionId::from_raw(50),
        layers: vec![test_layer(surface, pressure_geometry())],
        requested_sizes: BTreeMap::new(),
        presentation_states: BTreeMap::new(),
        presentation_settlements: BTreeSet::new(),
        configure_deliveries: 0,
        focus: None,
        deadline: Instant::now() + Duration::from_secs(60),
        update: sophia_engine::WmTransactionUpdate {
            commit: TransactionCommit {
                transaction: TransactionId::from_raw(50),
                outcome: TransactionOutcome::Committed,
                applied_surfaces: vec![surface],
            },
        },
        moved_surfaces: 0,
        staged_transactions: BTreeMap::from([(surface, first.transactions[0].clone())]),
        admission_surfaces: BTreeSet::from([surface]),
        source: None,
        policy_settlement: None,
    });
    for draw in 0..10_u64 {
        layout.observe_authority_batch(&backing_draw(surface, draw + 2, draw + 2, 9, false, false));
    }

    let queued = layout
        .pre_admission_groups
        .iter()
        .map(|group| group.transaction.raw())
        .collect::<Vec<_>>();
    assert_eq!(
        queued,
        [1, 11],
        "the staged group survives, the rest merge behind it"
    );
    assert_eq!(
        layout.pre_admission_groups[0].cpu_buffer_updates[0], first.cpu_buffer_updates[0],
        "the staged pixels are untouched"
    );
    let mut expected = vec![7; 64];
    expected[..16].fill(9);
    assert_eq!(queued_backing(&layout, surface), expected);
}

#[test]
fn a_draw_that_does_not_apply_leaves_the_selected_pixels_untouched() {
    let surface = SurfaceId::new(25, 1);
    let mut layout = PersistentLiveLayout::default();
    let first = backing_draw(surface, 1, 1, 7, true, true);
    layout.observe_authority_batch(&first);
    // A good patch followed by one four bytes short of the row it claims:
    // applying the first and then failing would leave newer pixels in the
    // group admission had already selected.
    let mut bad = backing_draw(surface, 2, 2, 9, false, false);
    let mut short = bad.cpu_buffer_updates[0].clone();
    let sophia_protocol::AuthorityCpuBufferUpdate::PatchBatch(patch) = &mut short else {
        unreachable!()
    };
    patch.patches[0].bytes = vec![9; 12].into();
    bad.cpu_buffer_updates.push(short);
    layout.observe_authority_batch(&bad);

    assert_eq!(
        layout.pre_admission_groups.len(),
        2,
        "both stay as they arrived"
    );
    assert_eq!(
        layout.pre_admission_groups[0].cpu_buffer_updates,
        first.cpu_buffer_updates
    );
    assert_eq!(
        layout.pre_admission_groups[1].cpu_buffer_updates,
        bad.cpu_buffer_updates
    );
    assert_eq!(layout.pre_admission_groups[0].transaction.raw(), 1);
}

/// One Present a client has not been answered for; never folded.
fn waiting_present(
    surface: SurfaceId,
    transaction: u64,
) -> sophia_protocol::AuthorityObservedTransactionBatch {
    let geometry = pressure_geometry();
    let transaction = TransactionId::from_raw(transaction);
    let mut batch = crate::live_session::wm_update_coordinator_batch(transaction);
    batch.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction,
        authority: sophia_protocol::AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: geometry,
        presentation_extent: PRESSURE_SIZE,
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::DmaBuf {
                handle: transaction.raw(),
            },
            PRESSURE_SIZE,
        ),
        damage: Region::single(geometry),
        readiness: sophia_protocol::SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
    });
    batch
        .present_submissions
        .push(sophia_protocol::AuthorityPresentSubmission {
            transaction,
            surface,
            buffer: BufferHandle::from_raw(transaction.raw()),
            x_offset: 0,
            y_offset: 0,
            acquire_fence: None,
            idle_fence: None,
        });
    batch
}

#[test]
fn a_full_quarantine_withdraws_its_largest_holder_not_the_session() {
    let limit = crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY;
    let capacity = crate::live_session::PRE_ADMISSION_GROUP_CAPACITY;
    let mut layout = PersistentLiveLayout::default();
    let mut transaction = 0;
    // Enough windows, each just inside its own limit, to fill the queue; the
    // first holds one entry more than the rest.
    let windows = (0..capacity.div_ceil(limit - 1) as u32)
        .map(|index| SurfaceId::new(40 + index, 1))
        .collect::<Vec<_>>();
    for surface in &windows {
        transaction += 1;
        layout.observe_authority_batch(&backing_draw(*surface, transaction, 1, 7, true, true));
    }
    'fill: for round in 0..limit {
        for (index, surface) in windows.iter().enumerate() {
            if round == limit - 2 && index != 0 {
                continue;
            }
            transaction += 1;
            layout.observe_authority_batch(&waiting_present(*surface, transaction));
            if !layout.pressure_withdrawals.is_empty() {
                break 'fill;
            }
        }
    }
    let withdrawn = layout
        .pressure_withdrawals
        .iter()
        .map(|(surface, _)| *surface)
        .collect::<Vec<_>>();

    assert_eq!(withdrawn, [windows[0]], "the largest holder pays");
    assert!(layout.pre_admission_groups.len() <= capacity);
    assert!(
        !layout
            .pre_admission_groups
            .iter()
            .any(|group| group.contains_surface(windows[0]))
    );
    // The draw that met the full queue belonged to someone else and is kept.
    assert_eq!(
        layout
            .pre_admission_groups
            .back()
            .unwrap()
            .transaction
            .raw(),
        transaction
    );
}

/// Fill `surface` to its own limit with Presents, then send one more.
fn exhaust_with_presents(layout: &mut PersistentLiveLayout, surface: SurfaceId, first: u64) {
    for index in 0..=crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY as u64 {
        layout.observe_authority_batch(&waiting_present(surface, first + index));
    }
}

fn routed_request(
    surface: SurfaceId,
    transaction: u64,
) -> sophia_protocol::AuthorityObservedTransactionBatch {
    let mut first = backing_draw(surface, transaction, 1, 7, true, true);
    let client = sophia_protocol::AuthorityClientId::from_raw(1);
    first.client = Some(client);
    add_test_surface_route(&mut first, surface, client);
    first
}

#[test]
fn pressure_asks_the_client_to_withdraw_and_forgets_the_admission() {
    let surface = SurfaceId::new(26, 1);
    let mut layout = PersistentLiveLayout::default();
    layout.observe_authority_batch(&routed_request(surface, 1));
    exhaust_with_presents(&mut layout, surface, 100);
    let mut controls = crate::session_control::SessionControlQueue::default();

    layout.request_pressure_withdrawals(&mut controls);

    assert_eq!(controls.pending_len(), 1);
    assert!(layout.pressure_withdrawals.is_empty());
    assert!(layout.pre_admission_groups.is_empty());
    assert!(!layout.surface_requires_admission(surface));
    assert_eq!(layout.take_withdrawn_admissions(), [surface]);
}

#[test]
fn a_full_control_queue_delays_the_request_without_an_error() {
    let surface = SurfaceId::new(27, 1);
    let mut layout = PersistentLiveLayout::default();
    layout.observe_authority_batch(&routed_request(surface, 1));
    exhaust_with_presents(&mut layout, surface, 100);
    let mut controls = crate::session_control::SessionControlQueue::default();
    let mut filler = 0;
    while controls
        .enqueue(
            sophia_protocol::AuthorityClientControlCommand {
                client: sophia_protocol::AuthorityClientId::from_raw(2),
                command: sophia_protocol::AuthorityControlCommand::ConfigureSurface {
                    transaction: TransactionId::from_raw(5_000 + filler),
                    surface: SurfaceId::new(900, 1),
                    geometry: pressure_geometry(),
                },
            },
            Instant::now(),
        )
        .is_ok()
    {
        filler += 1;
    }
    let full = controls.pending_len();

    layout.request_pressure_withdrawals(&mut controls);

    // Nothing was queued and nothing failed; the admission is already gone
    // and the request is kept for the next cycle.
    assert_eq!(controls.pending_len(), full);
    assert_eq!(layout.pressure_withdrawals.len(), 1);
    assert!(!layout.surface_requires_admission(surface));
}

#[test]
fn a_client_that_has_gone_is_not_asked() {
    let surface = SurfaceId::new(28, 1);
    let mut layout = PersistentLiveLayout::default();
    // No route was ever observed for this window.
    layout.observe_authority_batch(&backing_draw(surface, 1, 1, 7, true, true));
    exhaust_with_presents(&mut layout, surface, 100);
    let mut controls = crate::session_control::SessionControlQueue::default();

    layout.request_pressure_withdrawals(&mut controls);

    assert_eq!(controls.pending_len(), 0);
    assert!(layout.pressure_withdrawals.is_empty());
    assert!(!layout.surface_requires_admission(surface));
}

#[test]
fn a_window_sharing_a_queued_group_leaves_with_the_one_given_up() {
    let (loud, quiet, bystander) = (
        SurfaceId::new(29, 1),
        SurfaceId::new(30, 1),
        SurfaceId::new(31, 1),
    );
    let mut layout = PersistentLiveLayout::default();
    for (index, surface) in [loud, quiet, bystander].into_iter().enumerate() {
        layout.observe_authority_batch(&backing_draw(surface, 1 + index as u64, 1, 7, true, true));
    }
    // One client transaction presents to two of its windows at once.
    let mut shared = waiting_present(loud, 50);
    let other = waiting_present(quiet, 50);
    shared.transactions.extend(other.transactions);
    shared.present_submissions.extend(other.present_submissions);
    layout.observe_authority_batch(&shared);
    exhaust_with_presents(&mut layout, loud, 100);

    let mut withdrawn = layout
        .pressure_withdrawals
        .iter()
        .map(|(surface, _)| *surface)
        .collect::<Vec<_>>();
    withdrawn.sort();
    assert_eq!(
        withdrawn,
        [loud, quiet],
        "the shared group is settled whole"
    );
    assert!(layout.surface_requires_admission(bystander));
    assert_eq!(
        layout.pre_admission_groups.len(),
        1,
        "the bystander keeps its draw"
    );
    // Both Presents of the shared group are answered, together.
    let shared = layout
        .released_admission_groups
        .iter()
        .find(|group| group.transaction.raw() == 50)
        .unwrap();
    assert!(shared.superseded);
    assert_eq!(shared.present_submissions.len(), 2);
    // Both admissions are counted, though only one met the limit.
    assert_eq!(
        layout.admission_pressure_reports.occurrences(
            crate::live_session::PRE_ADMISSION_SURFACE_GROUPS,
            sophia_protocol::CapacitySaturationCause::DepthExhausted,
        ),
        2
    );
}

#[test]
fn the_pending_layout_stops_waiting_on_a_window_given_up() {
    let (surface, neighbour) = (SurfaceId::new(32, 1), SurfaceId::new(33, 1));
    let mut layout = PersistentLiveLayout::default();
    let first = backing_draw(surface, 1, 1, 7, true, true);
    layout.observe_authority_batch(&first);
    layout.pending = Some(PendingLiveWmLayout {
        transaction: TransactionId::from_raw(50),
        layers: vec![
            test_layer(surface, pressure_geometry()),
            test_layer(neighbour, pressure_geometry()),
        ],
        requested_sizes: BTreeMap::from([(surface, PRESSURE_SIZE), (neighbour, PRESSURE_SIZE)]),
        presentation_states: BTreeMap::new(),
        presentation_settlements: BTreeSet::new(),
        configure_deliveries: 0,
        focus: Some(surface),
        deadline: Instant::now() + Duration::from_secs(60),
        update: sophia_engine::WmTransactionUpdate {
            commit: TransactionCommit {
                transaction: TransactionId::from_raw(50),
                outcome: TransactionOutcome::Committed,
                applied_surfaces: vec![surface, neighbour],
            },
        },
        moved_surfaces: 0,
        staged_transactions: BTreeMap::from([(surface, first.transactions[0].clone())]),
        admission_surfaces: BTreeSet::from([surface]),
        source: None,
        policy_settlement: None,
    });
    exhaust_with_presents(&mut layout, surface, 100);

    let pending = layout.pending.as_ref().unwrap();
    assert_eq!(
        pending
            .layers
            .iter()
            .map(|layer| layer.surface)
            .collect::<Vec<_>>(),
        [neighbour]
    );
    assert_eq!(
        pending.requested_sizes.keys().copied().collect::<Vec<_>>(),
        [neighbour]
    );
    assert!(pending.staged_transactions.is_empty());
    assert!(pending.admission_surfaces.is_empty());
    assert_eq!(pending.focus, None);
}

#[test]
fn a_folded_draw_stays_out_of_projection_for_the_rest_of_its_run() {
    let surface = SurfaceId::new(34, 1);
    let mut layout = PersistentLiveLayout::default();
    let first = backing_draw(surface, 1, 1, 7, true, true);
    let second = backing_draw(surface, 2, 2, 9, false, false);
    // One run observes both batches before it projects either.
    layout.observe_authority_batch(&first);
    layout.observe_authority_batch(&second);
    assert_eq!(layout.pre_admission_groups.len(), 1);

    for batch in [&first, &second] {
        let (projected, released) = layout.projected_batch(batch);
        assert!(projected.transactions.is_empty());
        assert!(projected.cpu_buffer_updates.is_empty());
        assert!(released.is_empty());
    }
}

#[test]
fn presents_of_a_window_given_up_are_answered_once_and_never_raw() {
    let surface = SurfaceId::new(35, 1);
    let limit = crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY as u64;
    let mut layout = PersistentLiveLayout::default();
    layout.observe_authority_batch(&backing_draw(surface, 1, 1, 7, true, true));
    // A software Present is owed a completion exactly as a DMA-BUF one is.
    let mut software = backing_draw(surface, 2, 2, 9, true, false);
    software.software_present_submissions.push(
        sophia_protocol::AuthoritySoftwarePresentSubmission {
            transaction: TransactionId::from_raw(2),
            surface,
            acquire_fence: None,
            idle_fence: None,
        },
    );
    layout.observe_authority_batch(&software);
    for index in 0..limit - 2 {
        layout.observe_authority_batch(&waiting_present(surface, 100 + index));
    }
    assert!(layout.pressure_withdrawals.is_empty());
    let last = waiting_present(surface, 100 + limit);
    layout.observe_authority_batch(&last);
    assert_eq!(layout.pressure_withdrawals.len(), 1);

    // The Present that met the limit is not delivered raw beside its answer.
    let (projected, released) = layout.projected_batch(&last);
    assert!(projected.transactions.is_empty());
    assert!(projected.present_submissions.is_empty());
    // Every waiting Present, software one and the last included, comes out
    // once, marked superseded; the plain draw owed nothing and is dropped.
    assert_eq!(released.len() as u64, limit);
    assert!(released.iter().all(|group| group.superseded));
    assert_eq!(released[0].software_present_submissions.len(), 1);
    assert_eq!(released.last().unwrap().transaction, last.transaction);
    let (_, again) = layout.projected_batch(&last);
    assert!(again.is_empty(), "nothing is delivered twice");
}

#[test]
fn nothing_a_window_given_up_drew_in_the_run_is_projected_raw() {
    let surface = SurfaceId::new(36, 1);
    let limit = crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY as u64;
    let mut layout = PersistentLiveLayout::default();
    layout.begin_authority_run();
    // Patches with no replacement before them cannot be folded, so each is
    // queued; none carries a Present.
    let draws = (0..=limit)
        .map(|index| backing_draw(surface, 1 + index, 1 + index, 9, false, index == 0))
        .collect::<Vec<_>>();
    for draw in &draws {
        layout.observe_authority_batch(draw);
    }
    assert_eq!(layout.pressure_withdrawals.len(), 1);
    // It keeps drawing before it learns it was withdrawn: a plain draw, then
    // a Present, which is still owed its completion.
    let later = backing_draw(surface, 500, 500, 9, false, false);
    let presented = waiting_present(surface, 501);
    layout.observe_authority_batch(&later);
    layout.observe_authority_batch(&presented);
    assert_eq!(layout.pressure_withdrawals.len(), 1, "given up once");
    assert!(layout.pre_admission_groups.is_empty());

    let mut answered = Vec::new();
    for batch in draws.iter().chain([&later, &presented]) {
        let (projected, released) = layout.projected_batch(batch);
        assert!(projected.transactions.is_empty());
        assert!(projected.cpu_buffer_updates.is_empty());
        assert!(projected.present_submissions.is_empty());
        answered.extend(released);
    }
    assert_eq!(answered.len(), 1);
    assert!(answered[0].superseded);
    assert_eq!(answered[0].transaction.raw(), 501);

    // The next run starts clean: the window is an ordinary withdrawn one.
    layout.begin_authority_run();
    let (projected, _) = layout.projected_batch(&later);
    assert_eq!(projected.transactions.len(), 1);
}

#[test]
fn removing_a_window_given_up_keeps_the_completions_it_is_owed() {
    let surface = SurfaceId::new(37, 1);
    let mut layout = PersistentLiveLayout::default();
    layout.begin_authority_run();
    layout.observe_authority_batch(&backing_draw(surface, 1, 1, 7, true, true));
    exhaust_with_presents(&mut layout, surface, 100);
    let owed = layout.released_admission_groups.len();
    // Every Present sent, the one that met the limit included.
    assert_eq!(
        owed,
        crate::live_session::PRE_ADMISSION_SURFACE_GROUP_CAPACITY + 1
    );

    // The client destroys the window before the run is projected.
    layout.remove_surfaces(&[surface]);

    let mut removal =
        crate::live_session::wm_update_coordinator_batch(TransactionId::from_raw(900));
    removal.removed_surfaces.push(surface);
    let (projected, released) = layout.projected_batch(&removal);
    assert!(projected.transactions.is_empty());
    assert_eq!(released.len(), owed);
    assert!(released.iter().all(|group| group.superseded));
}

#[test]
fn pressure_is_reported_once_per_power_of_two_with_a_running_count() {
    let mut layout = PersistentLiveLayout::default();
    for window in 0..5_u32 {
        let surface = SurfaceId::new(60 + window, 1);
        layout.observe_authority_batch(&backing_draw(
            surface,
            1_000 * u64::from(window) + 1,
            1,
            7,
            true,
            true,
        ));
        exhaust_with_presents(&mut layout, surface, 1_000 * u64::from(window) + 100);
    }
    assert_eq!(layout.pressure_withdrawals.len(), 5);
    assert_eq!(
        layout.admission_pressure_reports.occurrences(
            crate::live_session::PRE_ADMISSION_SURFACE_GROUPS,
            sophia_protocol::CapacitySaturationCause::DepthExhausted,
        ),
        5
    );
}
