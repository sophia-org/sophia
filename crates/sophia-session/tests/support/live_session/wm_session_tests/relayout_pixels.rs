/// Each window's whole new picture, as one frontend batch.
fn answer_at(surface: SurfaceId, geometry: Rect, serial: u64) -> AuthorityObservedTransactionBatch {
    let size = Size {
        width: geometry.width,
        height: geometry.height,
    };
    let transaction = TransactionId::from_raw(serial);
    let mut batch = crate::live_session::wm_update_coordinator_batch(transaction);
    batch.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction,
        authority: AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: geometry,
        presentation_extent: size,
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::CpuBuffer { handle: serial },
            size,
        ),
        damage: Region::single(Rect {
            x: 0,
            y: 0,
            ..geometry
        }),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
    });
    batch
        .cpu_buffer_updates
        .push(sophia_protocol::AuthorityCpuBufferUpdate::Replace(
            sophia_protocol::AuthorityCpuBufferSnapshot {
                handle: serial,
                drawable: sophia_protocol::AuthorityLocalId::new(serial, 1),
                size,
                stride: u32::try_from(size.width * 4).unwrap(),
                format: sophia_backend_live::LIVE_RENDERER_SCANOUT_FORMAT_XRGB8888,
                generation: 1,
                bytes: std::sync::Arc::new(vec![
                    200;
                    usize::try_from(size.width * size.height * 4).unwrap()
                ]),
            },
        ));
    batch
}

/// Two windows resized by one layout answer in separate batches and then stay
/// quiet. The first answer lands while the layout still waits for the second;
/// both must stand where the layout put them once it commits.
#[test]
fn windows_that_answer_one_relayout_apart_all_reach_their_new_places() {
    let place = |x, y, height| Rect {
        x,
        y,
        width: 32,
        height,
    };
    let windows = [SurfaceId::new(21, 1), SurfaceId::new(22, 1)];
    let old = [place(0, 4, 36), place(32, 4, 36)];
    let next = [place(64, 0, 40), place(96, 0, 40)];
    let output = sophia_engine::HeadlessOutput {
        id: sophia_protocol::OutputId::from_raw(1),
        size: Size {
            width: 128,
            height: 40,
        },
        scale: 1,
    };
    let mut runtime = LiveProductionVisualRuntime::new(&[output], None).unwrap();
    let mut scene = LiveProductionCpuScene::new(output.size);
    let mut layout = PersistentLiveLayout::default();
    register_test_routes(&mut layout, &windows);
    for (surface, geometry) in windows.into_iter().zip(old) {
        layout.layers.insert(surface, test_layer(surface, geometry));
    }
    // The owner's order for one batch: observe, settle the layout, project,
    // produce.
    let mut turn = |layout: &mut PersistentLiveLayout, batch: AuthorityObservedTransactionBatch| {
        layout.observe_authority_batch(&batch);
        let committed = layout.resolve_pending().is_some();
        let (projected, released) = layout.projected_batch(&batch);
        let production = production_authority_batch(&projected, &released, layout).unwrap();
        let layers = layout.layers.values().cloned().collect::<Vec<_>>();
        runtime
            .run_cpu_production_cycle(LiveProductionCycleRequest {
                batch: &production,
                scene: &mut scene,
                raised_surface: None,
                focused_surface: None,
                cursor_presentation: LiveProductionCursorPresentation::Software(None),
                defer_frame: false,
                output_descriptors: &[output],
                native_scanout: None,
                wm_update: None,
                presentation_layout: &layers,
                geometry_routed_surfaces: &windows,
                chrome_surfaces: &[],
                indicator_publication: None,
                staged_cpu_buffer_handles: &[],
            })
            .unwrap();
        let places = windows.map(|surface| {
            runtime
                .committed_surfaces()
                .iter()
                .find(|state| state.surface == surface)
                .map(|state| state.geometry)
        });
        (committed, places)
    };
    turn(&mut layout, answer_at(windows[0], old[0], 31));
    let (_, places) = turn(&mut layout, answer_at(windows[1], old[1], 32));
    assert_eq!(places, old.map(Some));

    let transaction = TransactionId::from_raw(40);
    let proposal = LiveWmProposal {
        transaction,
        layers: windows
            .into_iter()
            .zip(next)
            .map(|(surface, geometry)| test_layer(surface, geometry))
            .collect(),
        requested_sizes: windows
            .into_iter()
            .zip(next)
            .map(|(surface, geometry)| {
                (
                    surface,
                    Size {
                        width: geometry.width,
                        height: geometry.height,
                    },
                )
            })
            .collect(),
        presentation_states: BTreeMap::new(),
        configure_deliveries: 0,
        focus: None,
        timeout: Duration::from_secs(60),
        update: sophia_engine::WmTransactionUpdate {
            commit: TransactionCommit {
                transaction,
                outcome: TransactionOutcome::Committed,
                applied_surfaces: windows.to_vec(),
            },
        },
        moved_surfaces: 0,
        source: None,
        policy_settlement: None,
    };
    let mut controls = crate::session_control::SessionControlQueue::default();
    assert!(layout.stage(proposal, &mut controls).unwrap().is_none());

    let (committed, places) = turn(&mut layout, answer_at(windows[0], next[0], 41));
    assert!(!committed, "the layout still waits for the second window");
    assert_eq!(places, old.map(Some));
    let (committed, places) = turn(&mut layout, answer_at(windows[1], next[1], 42));
    assert!(committed);
    assert_eq!(places, next.map(Some));
}
