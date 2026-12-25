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
        assert!(
            !layout
                .observe_authority_batch(&first)
                .admission_group_overflowed
        );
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
                !observation.admission_group_overflowed,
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
        assert!(
            !layout
                .observe_authority_batch(&patch)
                .admission_group_overflowed
        );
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
