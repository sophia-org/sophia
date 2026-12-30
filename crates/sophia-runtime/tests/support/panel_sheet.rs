use super::*;

// Only admission and placement are supplied. The pipeline owns the real control peer.
fn one_panel() -> (Bound, Pipeline) {
    let (mut state, _) = crate::shell_transport::negotiation_panel_tests::base();
    state.prepare_panel_listener().unwrap();
    crate::shell_transport::negotiation_panel_tests::authorize(&mut state, std::process::id());
    let peer = UnixStream::connect(state.socket_path()).unwrap();
    let accepted = state.endpoint.poll_expected().unwrap().unwrap();
    let (f, client, _) = Fixture::attach_over(1024, (accepted, peer), 0x0400_0783);
    let mut b = Bound::with_transport(f, state, 2);
    let state = &mut b.state;
    state.capabilities = 0x0400_0783;
    state.store_grant = GRANT;
    state.connection_epoch = GRANT.connection_epoch;
    assert!(state.bind_panel_sheet(&b.epochs).is_err());
    let store = b.epochs.allocations_mut(GRANT).unwrap();
    store
        .invalidate(
            tx(90),
            snapshot(1).allocation,
            ContentReason::AllocationLost,
        )
        .unwrap();
    store
        .publish_outputs(tx(91), TOPOLOGY + 1, store.outputs()[..1].to_vec())
        .unwrap();
    (b, client)
}

#[test]
fn sheet_rechecks_live_admission_even_when_the_context_is_unchanged() {
    let (mut b, _client) = one_panel();
    let binding = b.state.bind_panel_sheet(&b.epochs).unwrap();
    assert_eq!(binding.snapshot(), &snapshot(0));
    b.state.check_panel_sheet(&b.epochs, &binding).unwrap();
    b.live.store(false, Ordering::SeqCst);
    assert_eq!(
        b.state.check_panel_sheet(&b.epochs, &binding),
        Err(PanelStop::Custody(Errno::EACCES))
    );
    assert!(b.state.bind_panel_sheet(&b.epochs).is_err());
}

#[test]
fn sheet_requires_the_attached_private_peer_and_exclusive_grant() {
    for cause in [
        "public",
        "peer",
        "closed",
        "root",
        "connection",
        "grant",
        "store",
        "profile",
        "bytes",
    ] {
        let (mut b, _client) = one_panel();
        let binding = b.state.bind_panel_sheet(&b.epochs).unwrap();
        match cause {
            "public" => b.state.endpoint.restore_ordinary(),
            "peer" => b
                .state
                .endpoint
                .release_peer(b.state.endpoint.active_peer().unwrap())
                .unwrap(),
            "closed" => b.state.peer_closed = true,
            "root" => b.wire().export_mut().revoke(),
            "connection" => b.wire().connection.0 += 1,
            "grant" => b.state.content_grant.as_mut().unwrap().content_grant_epoch += 1,
            "store" => assert!(b.epochs.disconnect(GRANT)),
            "profile" => b.state.capabilities = 0,
            "bytes" => b.state.capabilities = 0x0800_0783,
            _ => unreachable!(),
        }
        assert!(
            b.state.check_panel_sheet(&b.epochs, &binding).is_err(),
            "{cause}"
        );
        assert!(b.state.bind_panel_sheet(&b.epochs).is_err(), "{cause}");
    }
}

#[test]
fn changing_topology_or_replacing_the_same_size_bar_ends_continuity() {
    let (mut b, _client) = one_panel();
    let first = b.state.bind_panel_sheet(&b.epochs).unwrap();
    let store = b.epochs.allocations_mut(GRANT).unwrap();
    store
        .publish_outputs(tx(92), TOPOLOGY + 2, store.outputs().to_vec())
        .unwrap();
    assert_eq!(
        b.state.check_panel_sheet(&b.epochs, &first),
        Err(PanelStop::OutputChange)
    );
    let binding = b.state.bind_panel_sheet(&b.epochs).unwrap();
    let mut next = snapshot(0);
    for edge in [1, 3] {
        let store = b.epochs.allocations_mut(GRANT).unwrap();
        let n = 3 + u64::from(edge);
        store
            .request(
                tx(92 + n),
                ContentAllocationRequest {
                    grant: GRANT,
                    output: next.output,
                    allocation_request_id: n,
                    operation: 2,
                    role: 1,
                    edge,
                    prior: next.allocation,
                    parent: Default::default(),
                    parent_presentation_epoch: 0,
                    anchor_parent_rect: Default::default(),
                    desired_width: next.logical.width,
                    desired_height: next.logical.height,
                    margins: Default::default(),
                },
                &[],
                0,
            )
            .unwrap();
        next.allocation.generation += 1;
        next.edge = edge;
        store.grant(n, next.clone(), &[]).unwrap();
        assert_eq!(
            b.state.check_panel_sheet(&b.epochs, &binding),
            Err(PanelStop::AllocationLost)
        );
        assert_eq!(b.state.bind_panel_sheet(&b.epochs).is_ok(), edge == 1);
    }
}

#[test]
fn closed_control_ends_the_binding_before_the_next_service_turn() {
    let (mut b, client) = one_panel();
    let binding = b.state.bind_panel_sheet(&b.epochs).unwrap();
    drop(client);
    // A concurrent child spawn may briefly hold the last file reference.
    // Establish the kernel hangup without running another service turn.
    let wire = b.wire();
    let socket = wire.server.barrier_socket(wire.connection).unwrap();
    let end = Instant::now() + WAIT;
    while !sophia_linux_peer::peer_gone(std::os::fd::AsFd::as_fd(&socket)).unwrap() {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    assert!(!b.state.peer_closed);
    assert_eq!(
        b.state.check_panel_sheet(&b.epochs, &binding),
        Err(PanelStop::PeerClosed)
    );
    assert!(b.state.bind_panel_sheet(&b.epochs).is_err());
}

#[test]
fn another_role_stream_cannot_continue_the_binding_even_for_the_same_process() {
    let (mut b, _client) = one_panel();
    let binding = b.state.bind_panel_sheet(&b.epochs).unwrap();
    let (mut other, _other_client) = one_panel();
    assert_eq!(b.wire().connection, other.wire().connection);
    assert!(
        other
            .state
            .check_panel_sheet(&other.epochs, &binding)
            .is_err()
    );
}

#[test]
fn an_unprotected_wire_cannot_supply_the_control() {
    let (mut b, _client) = one_panel();
    let (f, _pair, _) = Fixture::attach(1024);
    *b.wire() = f.wire;
    assert!(b.state.bind_panel_sheet(&b.epochs).is_err());
}

#[test]
fn control_credentials_must_match_the_protected_endpoint() {
    const PATH: &str = "SOPHIA_TEST_SHEET_ENDPOINT";
    if let Some(path) = std::env::var_os(PATH) {
        UnixStream::connect(path).unwrap();
        return;
    }
    let (mut b, _client) = one_panel();
    // Keep the authenticated wire alive while supplying another process as the active peer.
    let (mut other, _) = crate::shell_transport::negotiation_panel_tests::base();
    other.prepare_panel_listener().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("control_credentials_must_match_the_protected_endpoint")
        .env(PATH, other.socket_path())
        .spawn()
        .unwrap();
    crate::shell_transport::negotiation_panel_tests::authorize(&mut other, child.id());
    let accepted = other.endpoint.accept_expected_timeout(WAIT);
    assert!(child.wait().unwrap().success());
    let _accepted = accepted.unwrap();
    b.state.endpoint = other.endpoint;
    assert!(b.state.bind_panel_sheet(&b.epochs).is_err());
}

#[test]
fn sheet_wire_never_discloses_the_byte_channel() {
    let (mut b, _client) = one_panel();
    let path = b.state.socket_path().with_file_name("pixel-v1.sock");
    assert!(
        b.state
            .arm_panel_stream(test_budget(&b.budget), std::sync::mpsc::sync_channel(1).0)
            .is_err()
    );
    assert!(!path.exists());
    assert!(!b.wire().export().disclose_transfer());
}

pub(super) const LAYOUT: crate::PanelSheetLayout = crate::PanelSheetLayout {
    render_major: 226,
    render_minor: 128,
    width: 1920,
    height: 24,
    pitch: 7680,
    bytes: 184320,
};

fn listen(b: &mut Bound) {
    let limits = ContentLimits::prototype(GRANT);
    let mut fresh = ContentEpochRegistry::new(limits.max_session_retiring_bytes).unwrap();
    fresh.admit(limits).unwrap();
    b.state.arm_panel_sheet(&fresh).unwrap();
    assert!(b.state.arm_panel_sheet(&fresh).is_err());
}

fn arm(b: &mut Bound) {
    listen(b);
    b.state.stage_panel_sheet(&b.epochs, LAYOUT).unwrap();
}

fn queue_sheet(b: &Bound) -> OwnedFd {
    use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    let path = b.state.socket_path().with_file_name("t533.sheet");
    let socket = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    net::connect(&socket, &SocketAddrUnix::new(path).unwrap()).unwrap();
    socket
}

#[test]
fn joined_sheet_requires_current_grant_at_actual_take() {
    for fault in ["revoked", "closed", "topology", "none"] {
        let (mut b, _client) = one_panel();
        arm(&mut b);
        let side = queue_sheet(&b);
        b.state.grant_panel_sheet(&mut b.epochs).unwrap();
        assert!(!b.state.socket_path().with_file_name("t533.sheet").exists());
        match fault {
            "revoked" => b.live.store(false, Ordering::SeqCst),
            "closed" => drop(side),
            "topology" => {
                let store = b.epochs.allocations_mut(GRANT).unwrap();
                store
                    .publish_outputs(tx(96), TOPOLOGY + 2, store.outputs().to_vec())
                    .unwrap();
            }
            _ => {}
        }
        assert_eq!(
            b.state.take_panel_sheet(&b.epochs).is_ok(),
            fault == "none",
            "{fault}"
        );
        assert!(b.state.take_panel_sheet(&b.epochs).is_err());
        assert!(b.state.arm_panel_sheet(&b.epochs).is_err());
    }
}

#[test]
fn one_sheet_join_is_spent_even_without_a_live_peer() {
    for fault in ["absent", "closed", "stale", "never_armed"] {
        let (mut b, _client) = one_panel();
        let path = b.state.socket_path().with_file_name("t533.sheet");
        if fault != "never_armed" {
            arm(&mut b);
        }
        let _queued = match fault {
            "closed" => {
                drop(queue_sheet(&b));
                None
            }
            "stale" => {
                let socket = queue_sheet(&b);
                b.live.store(false, Ordering::SeqCst);
                Some(socket)
            }
            _ => None,
        };
        assert!(b.state.grant_panel_sheet(&mut b.epochs).is_err(), "{fault}");
        assert!(!path.exists());
        b.live.store(true, Ordering::SeqCst);
        assert!(b.state.arm_panel_sheet(&b.epochs).is_err());
        assert!(b.state.take_panel_sheet(&b.epochs).is_err());
    }
}

#[test]
fn sheet_export_is_read_only_and_ends_with_its_attachment() {
    use super::super::super::export::Node;
    use crate::authenticated_files::ProtectedFiles;
    use sophia_9p::{Export, OpenFlags, ReadOutcome, WalkName};
    let (mut b, _client) = one_panel();
    arm(&mut b);
    let _side = queue_sheet(&b);
    let name = WalkName::Child(b"sheet");
    assert_eq!(
        b.wire().export_mut().lookup(&Node::Root, name),
        Err(Errno::ENOENT)
    );
    b.state.grant_panel_sheet(&mut b.epochs).unwrap();
    let id = b.wire().connection;
    let files = b.wire().export_mut();
    let node = files.lookup(&Node::Root, name).unwrap();
    assert_eq!(files.describe(&node, None).size, 128);
    for flags in [1, 2, 512, 1024] {
        assert!(files.open(&node, OpenFlags(flags)).is_err());
    }
    let mut handle = files.open(&node, OpenFlags(0)).unwrap();
    let mut data = Vec::new();
    while data.len() < 128 {
        let ReadOutcome::Ready(part) = files
            .read(&node, &mut handle, data.len() as u64, 13)
            .unwrap()
        else {
            panic!("discovery waited")
        };
        assert!(!part.is_empty());
        data.extend(part);
    }
    assert_eq!(&data[..8], b"SS1D\x80\0\0\0");
    let fields: Vec<_> = data[8..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_le_bytes(*w))
        .collect();
    assert_eq!(
        fields,
        [
            1,
            2,
            TOPOLOGY + 1,
            21,
            5,
            11,
            1,
            71,
            1920,
            24,
            226,
            128,
            7680,
            184320,
            u32::from_le_bytes(*b"XR24").into()
        ]
    );
    assert_eq!(
        files.read(&node, &mut handle, 128, 1),
        Ok(ReadOutcome::Ready(Vec::new()))
    );
    files.reset_authenticated_root(id);
    assert_eq!(files.lookup(&Node::Root, name), Err(Errno::ENOENT));
    assert!(files.read(&node, &mut handle, 0, 1).is_err());
    assert!(b.state.take_panel_sheet(&b.epochs).is_err());
}

#[test]
fn sheet_requires_the_full_last_pitch_and_the_exact_placement() {
    for fault in [
        "short",
        "stride",
        "width",
        "limit",
        "device",
        "duplicate",
        "missing",
    ] {
        let (mut b, _client) = one_panel();
        listen(&mut b);
        let _side = queue_sheet(&b);
        let mut l = LAYOUT;
        match fault {
            "width" => l.width -= 1,
            "short" => {
                l.pitch += 64;
                l.bytes = u64::from(l.pitch) * 24 - 1;
            }
            "stride" => {
                l.pitch += 1;
                l.bytes += 4096;
            }
            "limit" => l.bytes = (4 << 20) + 1,
            "device" => l.render_major = 0,
            "duplicate" => b.state.stage_panel_sheet(&b.epochs, l).unwrap(),
            _ => {}
        }
        if fault != "missing" {
            assert_eq!(
                b.state.stage_panel_sheet(&b.epochs, l).is_ok(),
                fault == "width",
                "{fault}"
            );
        }
        assert!(b.state.grant_panel_sheet(&mut b.epochs).is_err(), "{fault}");
        assert!(!b.wire().export().has_sheet());
        assert!(b.state.take_panel_sheet(&b.epochs).is_err());
    }
}

#[path = "sheet_offers.rs"]
mod offers;
