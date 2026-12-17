use sophia_protocol::AuthoritySoftwarePresentSubmission;
use sophia_protocol::{AuthorityClientId, AuthoritySurfaceRouteObservation};
use sophia_protocol::{
    AuthorityKind, AuthorityLocalId, AuthoritySurface, BufferSource, NamespaceId, Rect, Region,
    SurfaceConstraints, SurfaceId, SurfacePresentationIntentKind, SurfacePresentationRole,
    SurfaceTransaction, SurfaceTransactionReadiness, TransactionId,
};
use sophia_x_authority::{
    X_ATOM_NONE, X_RANDR_GET_OUTPUT_PROPERTY_MINOR_OPCODE, X_RANDR_MAJOR_OPCODE,
    X11DispatchObservation, X11ObservedRequestStage, XAuthorityResponsePacket, XClientError,
    XClientOutput, XDispatchResult, XErrorCode, XWireClientResourceRange,
};

fn observation(outputs: Vec<XClientOutput>) -> X11DispatchObservation {
    X11DispatchObservation {
        transaction: TransactionId::from_raw(1),
        client: AuthorityClientId::from_raw(1),
        admission: None,
        resource_id_range: XWireClientResourceRange {
            base: 0x0020_0000,
            mask: 0x000f_ffff,
        },
        sequence: 1,
        major_opcode: 42,
        minor_opcode: 0,
        request_stage: X11ObservedRequestStage::Other,
        failure: None,
        result: XDispatchResult {
            response: None,
            outputs,
            metadata_candidates: Vec::new(),
        },
        surface_routes: Vec::new(),
        surface_output_reservations: Vec::new(),
        cpu_buffer_updates: Vec::new(),
        received_fd_count: 0,
        received_fds: Vec::new(),
        dri3_pixmap_import: None,
        dri3_fence_import: None,
        present_submission: None,
        software_present_submission: None,
        released_dma_bufs: Vec::new(),
        released_fences: Vec::new(),
        server_reply_fd_count: 0,
    }
}

#[test]
fn reparent_to_client_positioned_emits_policy_withdrawal() {
    let surface = SurfaceId::new(0x0020_0102, 1);
    let geometry = Rect {
        x: 12,
        y: 24,
        width: 640,
        height: 480,
    };
    let mut trace = observation(Vec::new());
    trace.major_opcode = 7;
    let mut response = XAuthorityResponsePacket::accepted(TransactionId::from_raw(1));
    response.surfaces.push(AuthoritySurface {
        authority: AuthorityKind::SophiaX,
        local_id: AuthorityLocalId::new(0x0020_0102, 1),
        surface,
        namespace: Some(NamespaceId::from_raw(1)),
        presentation: SurfacePresentationRole::ClientPositioned,
        kind: sophia_protocol::LayoutNodeKind::Popup,
        placement_preference: sophia_protocol::SurfacePlacementPreference::Floating,
        presentation_owner: None,
        stack_rank: 0,
        mapped: true,
        geometry,
        constraints: SurfaceConstraints {
            min_size: None,
            max_size: None,
        },
        generation: 1,
    });
    trace.result.response = Some(response);

    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&trace).unwrap();

    assert!(matches!(
        batch.presentation_intents.as_slice(),
        [intent]
            if intent.surface == surface
                && intent.kind == SurfacePresentationIntentKind::Withdraw
                && intent.role == SurfacePresentationRole::ClientPositioned
    ));
}

#[test]
fn passive_helper_surface_routes_do_not_enter_the_engine_route_table() {
    let presented = SurfaceId::new(0x0020_0103, 1);
    let helper = SurfaceId::new(0x0020_0104, 1);
    let client = AuthorityClientId::from_raw(1);
    let mut trace = observation(Vec::new());
    let mut response = XAuthorityResponsePacket::accepted(TransactionId::from_raw(1));
    response.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction: TransactionId::from_raw(1),
        authority: AuthorityKind::SophiaX,
        surface: presented,
        namespace: Some(NamespaceId::from_raw(1)),
        target_geometry: Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        },
        presentation_extent: sophia_protocol::Size {
            width: 640,
            height: 480,
        },
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::None,
            sophia_protocol::Size {
                width: 640,
                height: 480,
            },
        ),
        damage: Region::default(),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
    });
    for surface in [presented, helper] {
        response.surfaces.push(AuthoritySurface {
            authority: AuthorityKind::SophiaX,
            local_id: AuthorityLocalId::new(surface.index().into(), surface.generation()),
            surface,
            namespace: Some(NamespaceId::from_raw(1)),
            presentation: SurfacePresentationRole::PolicyManaged,
            kind: sophia_protocol::LayoutNodeKind::Toplevel,
            placement_preference: sophia_protocol::SurfacePlacementPreference::Default,
            presentation_owner: None,
            stack_rank: 0,
            mapped: false,
            geometry: Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            constraints: SurfaceConstraints {
                min_size: None,
                max_size: None,
            },
            generation: 1,
        });
    }
    trace.result.response = Some(response);
    trace.surface_routes = vec![
        AuthoritySurfaceRouteObservation {
            surface: presented,
            client,
            admission: None,
        },
        AuthoritySurfaceRouteObservation {
            surface: helper,
            client,
            admission: None,
        },
    ];

    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&trace).unwrap();

    assert_eq!(
        batch.surface_routes,
        [AuthoritySurfaceRouteObservation {
            surface: presented,
            client,
            admission: None,
        }]
    );
    assert!(
        batch
            .surface_presentations
            .iter()
            .any(|surface| surface.surface == helper),
        "the frontend may report helper facts without granting them a WM route"
    );
}

#[test]
fn a_client_positioned_map_publishes_its_owner_route_before_any_drawing() {
    let surface = SurfaceId::new(0x0020_0105, 2);
    let owner = AuthorityClientId::from_raw(1);
    let mut trace = observation(Vec::new());
    trace.major_opcode = 8;
    trace.client = AuthorityClientId::from_raw(2);
    let mut response = XAuthorityResponsePacket::accepted(trace.transaction);
    response.surfaces.push(AuthoritySurface {
        authority: AuthorityKind::SophiaX,
        local_id: AuthorityLocalId::new(surface.index().into(), surface.generation()),
        surface,
        namespace: Some(NamespaceId::from_raw(1)),
        presentation: SurfacePresentationRole::ClientPositioned,
        kind: sophia_protocol::LayoutNodeKind::Popup,
        placement_preference: sophia_protocol::SurfacePlacementPreference::Floating,
        presentation_owner: Some(SurfaceId::new(0x0020_0100, 1)),
        stack_rank: 2,
        mapped: true,
        geometry: Rect {
            x: 12,
            y: 24,
            width: 64,
            height: 32,
        },
        constraints: SurfaceConstraints {
            min_size: None,
            max_size: None,
        },
        generation: 1,
    });
    let route = AuthoritySurfaceRouteObservation {
        surface,
        client: owner,
        admission: None,
    };
    trace.surface_routes = vec![
        route,
        AuthoritySurfaceRouteObservation {
            surface: SurfaceId::new(surface.index(), surface.generation() - 1),
            client: owner,
            admission: None,
        },
    ];
    trace.result.response = Some(response);
    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&trace).unwrap();
    assert!(batch.transactions.is_empty());
    assert!(batch.cpu_buffer_updates.is_empty());
    assert!(
        batch.presentation_intents.is_empty(),
        "client-positioned maps require no policy intent"
    );
    assert!(
        matches!(batch.surface_presentations.as_slice(), [presentation] if presentation.surface == surface && presentation.mapped)
    );
    assert_eq!(
        batch.surface_routes,
        [route],
        "only the exact generation's owner accompanies mapping"
    );
    assert_ne!(
        batch.client,
        Some(owner),
        "batch sender need not own a shared-namespace surface"
    );
}

fn error(sequence: u16, major_code: u8, resource_id: u32) -> XClientOutput {
    protocol_error(XErrorCode::BadWindow, sequence, major_code, 0, resource_id)
}

fn protocol_error(
    code: XErrorCode,
    sequence: u16,
    major_code: u8,
    minor_code: u16,
    resource_id: u32,
) -> XClientOutput {
    XClientOutput::Error(XClientError {
        code,
        sequence,
        resource_id,
        minor_code,
        major_code,
    })
}

#[test]
fn protocol_error_observations_are_reduced_and_bounded() {
    let outputs = (0..20)
        .map(|sequence| error(sequence, 42, 0xdead_beef))
        .collect();
    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&observation(outputs))
        .expect("protocol errors produce an observation batch");

    assert_eq!(batch.protocol_errors.len(), 16);
    assert_eq!(
        batch.protocol_errors[0].code,
        XErrorCode::BadWindow.wire_code()
    );
    assert_eq!(batch.protocol_errors[0].sequence, 0);
    assert_eq!(batch.protocol_errors[0].minor_code, 0);
    assert_eq!(batch.protocol_errors[0].major_code, 42);
}

#[test]
fn only_exact_window_zero_geometry_probes_are_expected() {
    // GetGeometry takes a drawable, so its probe of None is BadDrawable.
    let outputs = vec![
        error(1, 3, 0),
        protocol_error(XErrorCode::BadDrawable, 2, 14, 0, 0),
        error(3, 3, 1),
        error(4, 7, 0),
        error(5, 14, 0),
    ];
    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&observation(outputs))
        .expect("protocol errors produce an observation batch");

    let sequences = |errors: &[sophia_protocol::AuthorityProtocolErrorObservation]| {
        errors
            .iter()
            .map(|error| error.sequence)
            .collect::<Vec<_>>()
    };
    assert_eq!(sequences(&batch.expected_protocol_errors), [1, 2]);
    assert_eq!(sequences(&batch.protocol_errors), [3, 4, 5]);
}

#[test]
fn only_atom_none_randr_output_property_errors_are_expected() {
    let outputs = vec![
        protocol_error(
            XErrorCode::BadAtom,
            1,
            X_RANDR_MAJOR_OPCODE,
            X_RANDR_GET_OUTPUT_PROPERTY_MINOR_OPCODE.into(),
            X_ATOM_NONE,
        ),
        protocol_error(
            XErrorCode::BadAtom,
            2,
            X_RANDR_MAJOR_OPCODE,
            X_RANDR_GET_OUTPUT_PROPERTY_MINOR_OPCODE.into(),
            0xffff_fffe,
        ),
        protocol_error(
            XErrorCode::BadAtom,
            3,
            X_RANDR_MAJOR_OPCODE,
            14,
            X_ATOM_NONE,
        ),
        protocol_error(
            XErrorCode::BadValue,
            4,
            X_RANDR_MAJOR_OPCODE,
            X_RANDR_GET_OUTPUT_PROPERTY_MINOR_OPCODE.into(),
            X_ATOM_NONE,
        ),
    ];
    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&observation(outputs))
        .expect("RANDR protocol errors produce an observation batch");

    assert_eq!(batch.expected_protocol_errors.len(), 1);
    assert_eq!(batch.expected_protocol_errors[0].sequence, 1);
    assert_eq!(batch.protocol_errors.len(), 3);
}

#[test]
fn present_request_preserves_complete_frame_evidence_for_cpu_storage() {
    let transaction_id = TransactionId::from_raw(9);
    let surface = SurfaceId::new(9, 1);
    let mut trace = observation(Vec::new());
    trace.request_stage = X11ObservedRequestStage::PresentPixmap;
    let mut response = XAuthorityResponsePacket::accepted(transaction_id);
    response.transactions.push(SurfaceTransaction {
        input_region: None,
        transaction: transaction_id,
        authority: AuthorityKind::SophiaX,
        surface,
        namespace: None,
        target_geometry: Rect {
            x: 0,
            y: 0,
            width: 500,
            height: 500,
        },
        presentation_extent: sophia_protocol::Size {
            width: 500,
            height: 500,
        },
        content: sophia_protocol::SurfaceContentSet::singleton(
            BufferSource::CpuBuffer { handle: 90 },
            sophia_protocol::Size {
                width: 500,
                height: 500,
            },
        ),

        damage: Region::single(Rect {
            x: 0,
            y: 0,
            width: 500,
            height: 500,
        }),
        readiness: SurfaceTransactionReadiness::Ready,
        timeout_msec: 250,
        previous_committed_generation: 0,
    });
    trace.result.response = Some(response);
    trace.software_present_submission = Some(AuthoritySoftwarePresentSubmission {
        transaction: transaction_id,
        surface,
        acquire_fence: None,
        idle_fence: None,
    });

    let batch = sophia_x_authority::observed_batch_from_dispatch_observation(&trace)
        .expect("Present transaction produces an observation batch");

    assert_eq!(
        batch.software_present_submissions,
        [AuthoritySoftwarePresentSubmission {
            transaction: transaction_id,
            surface,
            acquire_fence: None,
            idle_fence: None,
        }]
    );
}
