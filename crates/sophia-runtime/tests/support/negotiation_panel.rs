#![cfg(test)]
//! Private negotiation controls. Literal values remain independent of
//! the implementation, including in a build without the pilot.
use super::*;
use crate::{
    ContentEpochRegistry, ContentStoreProfile, ProtectionBackendKind, ProtectionDomainRole,
};
use std::sync::atomic::{AtomicU64, Ordering};
pub(super) const POLICY: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};
const WAIT: Duration = Duration::from_secs(5);

pub(super) fn base() -> (ShellComponentTransport, ContentEpochRegistry) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "panel-hello-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let state =
        ShellComponentTransport::bind_for_supervised_uid(path, rustix::process::geteuid().as_raw())
            .unwrap();
    (state, ContentEpochRegistry::new(64 << 20).unwrap())
}
pub(super) fn authorize(state: &mut ShellComponentTransport, pid: u32) {
    state
        .authorize_authenticated_peer(
            &ProtectionDomainEvidence {
                backend: ProtectionBackendKind::LinuxNamespace,
                supervisor_pid: std::process::id(),
                peer_pid: pid,
                roles: [ProtectionDomainRole::MetadataShell].into_iter().collect(),
            },
            Box::new(crate::image_test_authority::Factory),
        )
        .unwrap();
}
pub(super) fn reserve(
    state: &mut ShellComponentTransport,
    epochs: &mut ContentEpochRegistry,
    n: u64,
    profile: ContentStoreProfile,
) {
    state
        .reserve_content_with_profile(
            epochs,
            ContentLimits::prototype(ContentGrant {
                connection_epoch: n,
                content_grant_epoch: n,
            }),
            profile,
        )
        .unwrap();
}
fn offer(min: u16, max: u16, mask: u64) -> ShellV1ClientHello {
    ShellV1ClientHello {
        minimum_revision: min,
        maximum_revision: max,
        required_capabilities: mask,
    }
}
#[cfg(all(
    feature = "experimental-panel-transfer",
    feature = "experimental-native-frame-transaction"
))]
#[test]
fn retained_panel_requires_both_exact_opt_ins() {
    let (mut s, mut epochs) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    if !prepare_if_supported(&mut s) {
        return;
    }
    authorize(&mut s, std::process::id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    s.begin_retained_panel_file_negotiation(&epochs, 1, WAIT, POLICY)
        .unwrap();
    for bit in 0..64 {
        assert!(
            s.select_negotiation(
                &mut epochs,
                1,
                POLICY,
                offer(18, 18, 0x0804_0781 ^ (1 << bit))
            )
            .is_err()
        );
    }
    for (a, b) in [(13, 13), (14, 14), (16, 16), (17, 18), (18, 19)] {
        assert!(
            s.select_negotiation(&mut epochs, 1, POLICY, offer(a, b, 0x0804_0781))
                .is_err()
        );
    }
    let (w, _) = s
        .select_negotiation(&mut epochs, 1, POLICY, offer(18, 18, 0x0804_0781))
        .unwrap();
    assert_eq!((w.selected_revision, w.capabilities), (18, 0x0804_0783));
    assert!(s.image_config.is_none());
    s.disconnect(&mut epochs).unwrap();
}

#[test]
fn ordinary_owner_never_selects_the_disposable_profile() {
    let (mut s, mut epochs) = base();
    authorize(&mut s, std::process::id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    s.begin_file_negotiation(&epochs, 1, WAIT, POLICY).unwrap();
    for input in [
        offer(18, 18, 0x0804_0781),
        offer(16, 16, 0x0200_0781),
        offer(18, 18, 0x0800_0781),
        offer(18, 18, 0x781),
        offer(6, 6, 0x0800_0781),
        offer(1, 18, 0x0800_0781),
    ] {
        assert!(s.select_negotiation(&mut epochs, 1, POLICY, input).is_err());
    }
    let (ok, _) = s
        .select_negotiation(&mut epochs, 1, POLICY, offer(6, 6, 0x781))
        .unwrap();
    assert_eq!((ok.selected_revision, ok.capabilities), (6, 0x783));
    s.disconnect(&mut epochs).unwrap();
}

#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn one_exact_profile_then_a_fresh_ordinary_handshake() {
    let (mut s, mut epochs) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    if !prepare_if_supported(&mut s) {
        return;
    }
    authorize(&mut s, std::process::id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    s.begin_panel_file_negotiation(&epochs, 1, WAIT, POLICY)
        .unwrap();
    // Neither the old private peer nor its bit under a new revision works.
    for input in [offer(16, 16, 0x0200_0781), offer(18, 18, 0x0200_0781)] {
        assert!(s.select_negotiation(&mut epochs, 1, POLICY, input).is_err());
    }
    for i in 0..64 {
        assert!(
            s.select_negotiation(
                &mut epochs,
                1,
                POLICY,
                offer(18, 18, 0x0800_0781 ^ (1 << i))
            )
            .is_err(),
            "bit {i}"
        );
    }
    for (min, max) in [
        (0, 16),
        (6, 6),
        (10, 10),
        (13, 13),
        (14, 14),
        (15, 15),
        (15, 16),
        (16, 17),
        (16, 16),
        (17, 17),
        (17, 18),
        (18, 19),
    ] {
        assert!(
            s.select_negotiation(&mut epochs, 1, POLICY, offer(min, max, 0x0800_0781))
                .is_err()
        );
    }
    let (ok, limits) = s
        .select_negotiation(&mut epochs, 1, POLICY, offer(18, 18, 0x0800_0781))
        .unwrap();
    assert_eq!((ok.selected_revision, ok.capabilities), (18, 0x0800_0783));
    assert_eq!(limits.unwrap().grant.connection_epoch, 1);
    assert!(s.image_config.is_none());
    s.disconnect(&mut epochs).unwrap();
    // Same supervisor, new connection. Rollback has its own configured
    // r10 source and must never inherit the one-shot handshake.
    authorize(&mut s, std::process::id());
    reserve(&mut s, &mut epochs, 2, ContentStoreProfile::Legacy);
    let (mut discovery, limits, formats, bounds) =
        crate::shell_transport::owned_copy::wire_tests::config();
    discovery.connection_epoch = 2;
    s.configure_image_channel(discovery, limits, formats, bounds)
        .unwrap();
    assert!(
        s.begin_panel_file_negotiation(&epochs, 2, WAIT, POLICY)
            .is_err()
    );
    s.begin_file_negotiation(&epochs, 2, WAIT, POLICY).unwrap();
    assert!(
        s.select_negotiation(&mut epochs, 2, POLICY, offer(18, 18, 0x0800_0781))
            .is_err()
    );
    let (rollback, _) = s
        .select_negotiation(&mut epochs, 2, POLICY, offer(10, 10, 0x8781))
        .unwrap();
    assert_eq!(
        (rollback.selected_revision, rollback.capabilities),
        (10, 0x8783)
    );
}
#[cfg(feature = "experimental-panel-transfer")]
#[test]
fn private_owner_needs_the_bar_reservation_and_authority_before_start() {
    let (mut s, mut e) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    if !prepare_if_supported(&mut s) {
        return;
    }
    reserve(&mut s, &mut e, 1, ContentStoreProfile::Legacy);
    assert!(s.begin_panel_file_negotiation(&e, 1, WAIT, POLICY).is_err());
    authorize(&mut s, std::process::id());
    for policy in [
        ShellContentAdmissionPolicy::Denied,
        ShellContentAdmissionPolicy::Unavailable,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: false,
        },
    ] {
        assert!(s.begin_panel_file_negotiation(&e, 1, WAIT, policy).is_err());
    }
    assert!(s.begin_panel_file_negotiation(&e, 2, WAIT, POLICY).is_err());
    assert!(s.negotiation.is_none());
    for profile in [
        ContentStoreProfile::Edge,
        ContentStoreProfile::PersistentCatalog,
        ContentStoreProfile::NativeLauncher,
    ] {
        let (mut s, mut e) = base();
        #[cfg(feature = "experimental-resident-transfer")]
        s.prepare_panel_listener().unwrap();
        authorize(&mut s, std::process::id());
        reserve(&mut s, &mut e, 1, profile);
        assert!(s.begin_panel_file_negotiation(&e, 1, WAIT, POLICY).is_err());
        assert!(s.negotiation.is_none());
    }
}

#[test]
#[cfg(feature = "experimental-panel-transfer")]
#[ignore = "requires SOPHIA_PANEL_HELLO, the private Rust SDK peer"]
fn sdk_negotiates_only_the_one_selected_panel_connection() {
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let (mut state, mut epochs) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    state.prepare_panel_listener().unwrap();
    let (mut response, writer) = UnixStream::pair().unwrap();
    response.set_nonblocking(true).unwrap();
    let mut child = Guard(
        Command::new(std::env::var_os("SOPHIA_PANEL_HELLO").unwrap())
            .env_clear()
            .arg(state.socket_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .spawn()
            .unwrap(),
    );
    authorize(&mut state, child.0.id());
    reserve(&mut state, &mut epochs, 1, ContentStoreProfile::Legacy);
    state
        .begin_panel_file_negotiation(&epochs, 1, WAIT, POLICY)
        .unwrap();
    child.0.stdin.as_mut().unwrap().write_all(&[1]).unwrap();
    let until = Instant::now() + WAIT;
    let mut received = Vec::new();
    let mut ready = false;
    while received.len() < 6 {
        assert!(Instant::now() < until, "incomplete hello {received:?}");
        if ready {
            state.service_owner_turn(&mut epochs).unwrap();
        } else if let Some(w) = state.poll_negotiation(&mut epochs, 65536).unwrap() {
            assert_eq!((w.selected_revision, w.capabilities), (18, 0x0800_0783));
            assert_eq!(state.content_grant().unwrap().connection_epoch, 1);
            ready = true;
        }
        let mut buf = [0; 8];
        match response.read(&mut buf) {
            Ok(0) => panic!("peer ended before its limits"),
            Ok(n) => received.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::yield_now(),
            Err(e) => panic!("{e}"),
        }
    }
    assert!(ready);
    assert_eq!(received, b"READY\n");
    let wire = state.wire.as_ref().unwrap();
    // Completing negotiation alone can disclose neither transfer file.
    assert!(!wire.export().disclose_transfer());
    assert!(state.image_config.is_none());
    state.visit_poll_roles(|role, _| {
        assert!(!matches!(
            role,
            crate::ShellPollRole::ImageSocket | crate::ShellPollRole::ImageListener
        ))
    });
    child.0.stdin.as_mut().unwrap().write_all(&[2]).unwrap();
    while child.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < until, "peer failed to end");
        std::thread::yield_now();
    }
    assert!(child.0.wait().unwrap().success());
    state.disconnect(&mut epochs).unwrap();
    assert!(state.content_grant().is_none());
    assert_eq!(epochs.reserved_bytes(), 0);
}

#[cfg(feature = "experimental-resident-transfer")]
fn prepare_if_supported(s: &mut ShellComponentTransport) -> bool {
    use std::os::fd::AsFd;
    let (probe, _) = UnixStream::pair().unwrap();
    if let Err(e) = sophia_linux_peer::byte_stream::restrict(probe.as_fd()) {
        assert_eq!(
            e.raw_os_error(),
            Some(rustix::io::Errno::NOPROTOOPT.raw_os_error())
        );
        assert!(s.prepare_panel_listener().is_err());
        assert!(std::env::var_os("SOPHIA_T533_REQUIRE_PASSRIGHTS").is_none());
        eprintln!("SO_PASSRIGHTS unavailable, panel refused before listen");
        return false;
    }
    s.prepare_panel_listener().unwrap();
    true
}

#[cfg(feature = "experimental-resident-transfer")]
#[path = "panel_byte_stream.rs"]
mod byte_stream;

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[test]
fn sheet_profile_is_exact_and_never_a_byte_or_recovery_choice() {
    for sheet in [false, true] {
        let (mut s, mut e) = base();
        s.prepare_panel_listener().unwrap();
        authorize(&mut s, std::process::id());
        reserve(&mut s, &mut e, 1, ContentStoreProfile::Legacy);
        if sheet {
            s.begin_sheet_file_negotiation(&e, 1, WAIT, POLICY).unwrap();
        } else {
            s.begin_panel_file_negotiation(&e, 1, WAIT, POLICY).unwrap();
        }
        let (revision, mask) = if sheet {
            (17, 0x0400_0781)
        } else {
            (18, 0x0800_0781)
        };
        let opposite = if sheet {
            offer(18, 18, 0x0800_0781)
        } else {
            offer(17, 17, 0x0400_0781)
        };
        assert!(
            s.select_negotiation(&mut e, 1, POLICY, opposite).is_err(),
            "accepted the other carrier"
        );
        for i in 0..64 {
            assert!(
                s.select_negotiation(
                    &mut e,
                    1,
                    POLICY,
                    offer(revision, revision, mask ^ (1 << i))
                )
                .is_err()
            );
        }
        for (a, b) in [(16, 17), (10, 10), (13, 13), (0, 17), (17, 18)] {
            assert!(
                s.select_negotiation(&mut e, 1, POLICY, offer(a, b, mask))
                    .is_err()
            );
        }
        let (welcome, limits) = s
            .select_negotiation(&mut e, 1, POLICY, offer(revision, revision, mask))
            .unwrap();
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (revision, mask | 2)
        );
        assert!(limits.is_some());
        assert!(super::files::encode_negotiated(welcome, true).is_ok());
        s.disconnect(&mut e).unwrap();
        authorize(&mut s, std::process::id());
        reserve(&mut s, &mut e, 2, ContentStoreProfile::Legacy);
        s.begin_file_negotiation(&e, 2, WAIT, POLICY).unwrap();
        for (min, max) in [(6, 6), (6, 17)] {
            assert!(
                s.select_negotiation(&mut e, 2, POLICY, offer(min, max, 0x0400_0781))
                    .is_err(),
                "ordinary handshake admitted sheet bit"
            );
        }
        assert!(
            s.select_negotiation(&mut e, 2, POLICY, offer(17, 17, 0x0400_0781))
                .is_err()
        );
        assert!(
            s.select_negotiation(&mut e, 2, POLICY, offer(6, 6, 0x781))
                .is_ok()
        );
    }
}

#[cfg(all(feature = "experimental-panel-transfer", target_os = "linux"))]
#[test]
fn pending_stream_needs_room_before_bind_and_refuses_unsolicited_data() {
    use crate::image_budget::ImageBudget;
    use crate::shell_transport::files::Listening;
    use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    use std::io::Write;

    let (state, _) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    let mut state = state;
    #[cfg(feature = "experimental-resident-transfer")]
    if !prepare_if_supported(&mut state) {
        return;
    }
    let path = state.socket_path().with_file_name("pixel-v1.sock");
    let parent = ImageBudget::new(u64::MAX);
    let bind = |budget: &ImageBudget| Listening::bind(path.clone(), budget);
    let first = bind(&parent).unwrap();
    let q = parent.used();
    assert!(q >= 128 * 1024);
    // A failed bind cannot remove another listener or keep its own debit.
    assert!(bind(&parent).is_err());
    assert_eq!(parent.used(), q);
    assert!(path.exists());
    drop(first);
    assert_eq!(parent.used(), 0);
    assert!(matches!(
        bind(&parent.within(q - 1)),
        Err(ShellTransportError::ContentQueueSaturated)
    ));
    assert!(!path.exists());
    assert_eq!(parent.used(), 0);

    for data in [true, false] {
        let pending = bind(&parent.within(q)).unwrap();
        let mut peer = std::os::unix::net::UnixStream::connect(&path).unwrap();
        let extra = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            None,
        )
        .unwrap();
        assert_eq!(
            net::connect(&extra, &SocketAddrUnix::new(&path).unwrap()),
            Err(rustix::io::Errno::AGAIN)
        );
        if data {
            peer.write_all(&[1]).unwrap();
        } else {
            drop(peer);
        }
        assert_eq!(parent.used(), q);
        assert!(matches!(
            pending.accept(),
            Err(ShellTransportError::WrongContentGrant)
        ));
        assert!(!path.exists());
        assert_eq!(parent.used(), 0);
    }
}

#[cfg(all(
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
mod r20 {
    use super::*;
    use crate::r20_test_frame::{allows, flagged, permissions};
    use crate::raw_file_test_peer::Peer;
    use sophia_protocol::shell_files::{
        ShellFileHeader, ShellFileKind, encode_shell_file_limits, encode_shell_file_negotiate,
    };

    fn raised(n: u64) -> ContentLimits {
        let mut limits = ContentLimits::prototype(ContentGrant {
            connection_epoch: n,
            content_grant_epoch: n,
        });
        limits.max_candidate_targets = 128;
        limits.max_popout_extent_px = 2048;
        limits
    }

    fn begin(n: u64) -> Option<(ShellComponentTransport, ContentEpochRegistry)> {
        let (mut s, mut e) = base();
        if !prepare_if_supported(&mut s) {
            return None;
        }
        authorize(&mut s, std::process::id());
        s.reserve_content(&mut e, raised(n)).unwrap();
        Some((s, e))
    }

    const ALL: crate::ContentPointerPermissions = crate::ContentPointerPermissions {
        hover: true,
        press: true,
        drag: true,
    };
    /// What a client asks for without the pointer extension, and with it.
    const BASE: u64 = 0x3004_0781;
    const POINTER: u64 = 0x7004_0781;

    #[test]
    fn a_permission_needs_the_capability_and_the_capability_grants_nothing() {
        use super::super::negotiation_panel::{POINTER, Profile};
        let none = crate::ContentPointerPermissions::default();
        let base = 0x3004_0783;
        assert_eq!(Profile::R20(ALL).pointer_permissions(base), none);
        assert_eq!(Profile::R20(ALL).pointer_permissions(base | POINTER), ALL);
        assert_eq!(Profile::R20(none).pointer_permissions(base | POINTER), none);
        assert_eq!(Profile::Popout.pointer_permissions(base | POINTER), none);
        for bits in 0..8 {
            let pointer = crate::ContentPointerPermissions {
                hover: bits & 1 != 0,
                press: bits & 2 != 0,
                drag: bits & 4 != 0,
            };
            let bytes =
                crate::panel_r20::encode_limits(1, &raised(1), base | POINTER, pointer).unwrap();
            let l = sophia_protocol::shell_r20::Limits::decode(&bytes, POINTER).unwrap();
            assert_eq!(
                (l.hover_granted, l.press_granted, l.drag_granted),
                (pointer.hover, pointer.press, pointer.drag)
            );
            // The SDK refuses a grant without the capability.
            let bare = crate::panel_r20::encode_limits(1, &raised(1), base, pointer);
            assert_eq!(bare.is_ok(), pointer == none);
            let drag = if pointer.drag { (256, 60_000) } else { (0, 0) };
            assert_eq!((l.drag_axis_steps, l.drag_max_rate_millihz), drag);
        }
    }

    /// Every offer of the contract's table, against a host with the pointer
    /// extension and no other.
    #[test]
    fn only_the_exact_base_or_the_pointer_offer_is_selected() {
        let table = include_str!("../../../../protocol/golden/sophia-shell-r20-selection.tsv");
        let (mut checked, mut selected) = (0, 0);
        for row in table.lines().filter(|l| l.starts_with("offer\t")) {
            let f: Vec<_> = row.split('\t').collect();
            let mask = u64::from_str_radix(&f[4][2..], 16).unwrap();
            let (min, max) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            let Some((mut s, mut e)) = begin(1) else {
                return;
            };
            s.begin_r20_negotiation(&e, 1, WAIT, POLICY, ALL).unwrap();
            let got = s.select_negotiation(&mut e, 1, POLICY, offer(min, max, mask));
            if (min, max) == (20, 20) && matches!(mask, BASE | POINTER) {
                let (w, limits) = got.unwrap();
                assert_eq!((w.selected_revision, w.capabilities), (20, mask | 2));
                assert_eq!(limits, Some(raised(1)));
                selected += 1;
            } else {
                assert!(got.is_err(), "{}", f[1]);
            }
            s.disconnect(&mut e).unwrap();
            checked += 1;
        }
        // Two rows ask for the pointer, for hosts with and without it.
        assert_eq!((checked, selected), (18, 4));
    }

    #[test]
    fn neither_revision_reaches_the_other_on_one_connection() {
        let Some((mut s, mut e)) = begin(1) else {
            return;
        };
        s.begin_r20_negotiation(&e, 1, WAIT, POLICY, ALL).unwrap();
        let hello = |revision| offer(revision, revision, 0x3004_0781);
        for input in [hello(19), offer(19, 20, 0x3004_0781), hello(21)] {
            assert!(s.select_negotiation(&mut e, 1, POLICY, input).is_err());
        }
        s.disconnect(&mut e).unwrap();
        let (mut s, mut e) = base();
        s.prepare_panel_listener().unwrap();
        authorize(&mut s, std::process::id());
        reserve(&mut s, &mut e, 2, ContentStoreProfile::Legacy);
        s.begin_popout_negotiation(&e, 2, WAIT, POLICY).unwrap();
        assert!(s.select_negotiation(&mut e, 2, POLICY, hello(20)).is_err());
        let (w, _) = s.select_negotiation(&mut e, 2, POLICY, hello(19)).unwrap();
        assert_eq!((w.selected_revision, w.capabilities), (19, 0x3004_0783));
        s.disconnect(&mut e).unwrap();
    }

    #[test]
    fn limits_are_whole_at_20_and_unchanged_at_19() {
        use crate::shell_transport::files::encode_limits_object;
        let bytes = crate::panel_r20::encode_limits(1, &raised(1), 0, Default::default()).unwrap();
        assert_eq!(bytes.len(), 32 + 296);
        let read = sophia_protocol::shell_r20::Limits::decode(&bytes, 0).unwrap();
        assert_eq!(read.base, raised(1));
        assert!(!read.hover_granted && !read.press_granted && !read.drag_granted);
        // The larger limits never go out at 19, and 19 keeps its bytes.
        assert!(encode_limits_object(1, &raised(1)).is_err());
        let old = ContentLimits::prototype(raised(1).grant);
        let header = ShellFileHeader {
            kind: ShellFileKind::Limits,
            connection_epoch: 1,
            submission_id: 0,
            sequence: 0,
        };
        assert_eq!(
            encode_limits_object(1, &old).unwrap(),
            encode_shell_file_limits(header, old).unwrap()
        );
    }

    /// One authenticated client on the real socket: its offer, the welcome, the
    /// whole `limits` file, and what `then` does with the open connection.
    fn connect<T: Send + 'static>(
        s: &mut ShellComponentTransport,
        e: &mut ContentEpochRegistry,
        revision: u16,
        mask: u64,
        then: impl FnOnce(&mut Peer) -> T + Send + 'static,
    ) -> (ShellV1ServerWelcome, Vec<u8>, T) {
        let path = s.socket_path().to_owned();
        let client = std::thread::spawn(move || {
            let mut peer = Peer::connect(&path);
            peer.authenticate();
            // It then reads only headers, which all revisions share.
            peer.set_revision(20);
            let header = ShellFileHeader {
                kind: ShellFileKind::Negotiate,
                connection_epoch: 1,
                submission_id: 1,
                sequence: 0,
            };
            let hello =
                encode_shell_file_negotiate(header, offer(revision, revision, mask)).unwrap();
            assert_eq!(peer.submit(&hello).0, 119);
            peer.clear();
            let kinds = [(); 2].map(|()| {
                let event = peer.next_event();
                peer.ack(&event);
                u16::from_le_bytes([event[6], event[7]])
            });
            assert_eq!(
                kinds,
                [ShellFileKind::Submitted, ShellFileKind::Negotiated].map(|k| k as u16)
            );
            peer.open(7, b"limits", 0);
            let mut bytes = Vec::new();
            loop {
                let part = peer.read(7, bytes.len() as u64);
                if part.is_empty() {
                    break;
                }
                bytes.extend(part);
            }
            (bytes, then(&mut peer))
        });
        let until = std::time::Instant::now() + WAIT;
        let mut welcome = None;
        while !client.is_finished() {
            assert!(std::time::Instant::now() < until, "client hung");
            if welcome.is_some() {
                s.service_owner_turn(e).unwrap();
            } else {
                welcome = s.poll_negotiation(e, 65536).unwrap();
            }
            std::thread::yield_now();
        }
        let (bytes, then) = client.join().unwrap();
        (welcome.unwrap(), bytes, then)
    }

    /// Submits a commit with these flags and returns the errno, if any.
    fn try_flags(peer: &mut Peer, id: &mut u64, flags: u32) -> Option<u32> {
        try_bytes(peer, id, flagged(flags))
    }

    /// An acknowledgement of a hover that was never sent.
    fn ack() -> Vec<u8> {
        sophia_protocol::shell_r20::pointer::PointerAck {
            submission_id: 1,
            transaction: sophia_protocol::TransactionId::from_raw(1),
            grant: raised(1).grant,
            kind: sophia_protocol::shell_r20::pointer::AckKind::Hover,
            sequence: 1,
        }
        .encode()
        .unwrap()
    }

    fn try_bytes(peer: &mut Peer, id: &mut u64, mut bytes: Vec<u8>) -> Option<u32> {
        *id += 1;
        bytes[16..24].copy_from_slice(&id.to_le_bytes());
        let (kind, body) = peer.submit(&bytes);
        peer.clear();
        (kind != 119).then(|| {
            assert_eq!(kind, 7);
            u32::from_le_bytes(body[..4].try_into().unwrap())
        })
    }

    #[test]
    fn a_client_without_the_extension_gets_nothing_that_the_profile_allows() {
        let Some((mut s, mut e)) = begin(1) else {
            return;
        };
        s.begin_r20_negotiation(&e, 1, WAIT, POLICY, ALL).unwrap();
        let (welcome, bytes, refused) = connect(&mut s, &mut e, 20, BASE, |peer| {
            let mut id = 1;
            assert_eq!(try_bytes(peer, &mut id, ack()), Some(13));
            [1, 2, 4, 8, 18, 34, 64].map(|flags| try_flags(peer, &mut id, flags))
        });
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (20, BASE | 2)
        );
        assert_eq!(
            bytes,
            crate::panel_r20::encode_limits(1, &raised(1), 0, Default::default()).unwrap()
        );
        assert_eq!(refused, [Some(22); 7]);
        assert!(!s.pointer_negotiated());
        assert_eq!(s.pointer_permissions(), Default::default());
        assert!(!s.reserve_pointer(&e, 1, false));
        s.disconnect(&mut e).unwrap();
    }

    #[test]
    fn each_combination_of_permissions_reaches_the_client_and_binds_its_flags() {
        for bits in 0..8 {
            let Some((mut s, mut e)) = begin(1) else {
                return;
            };
            let granted = permissions(bits);
            s.begin_r20_negotiation(&e, 1, WAIT, POLICY, granted)
                .unwrap();
            assert_eq!(s.pointer_permissions(), Default::default());
            let (welcome, bytes, receipt) = connect(&mut s, &mut e, 20, POINTER, move |peer| {
                let mut id = 1;
                // The last word is a flag that does not exist.
                for flags in (0..=64).filter(|flags| !allows(granted, *flags)) {
                    assert_eq!(try_flags(peer, &mut id, flags), Some(22), "{bits} {flags}");
                }
                let most = (0..64).rev().find(|flags| allows(granted, *flags));
                assert_eq!(try_flags(peer, &mut id, most.unwrap()), None, "{bits}");
                let receipt = peer.next_event();
                let word = |at: usize| u64::from_le_bytes(receipt[at..at + 8].try_into().unwrap());
                (receipt[6], word(32) == id, word(40))
            });
            assert_eq!(receipt, (18, true, 281), "the refused ones left no trace");
            assert_eq!(
                (welcome.selected_revision, welcome.capabilities),
                (20, POINTER | 2)
            );
            let extension = sophia_protocol::shell_r20::TARGET_POINTER;
            let l = sophia_protocol::shell_r20::Limits::decode(&bytes, extension).unwrap();
            assert_eq!(l.base, raised(1));
            assert_eq!(
                (l.hover_granted, l.press_granted, l.drag_granted),
                (granted.hover, granted.press, granted.drag)
            );
            let (steps, rate) = if granted.drag { (256, 60_000) } else { (0, 0) };
            assert_eq!((l.drag_axis_steps, l.drag_max_rate_millihz), (steps, rate));
            assert_eq!(l.max_overlays, 0);
            // Session and the bundle see what the client read.
            assert!(s.pointer_negotiated());
            assert_eq!(s.pointer_permissions(), granted);
            let store = e.active_candidates_mut(raised(1).grant).unwrap();
            assert_eq!(u32::from(store.drag_axis_steps()), steps);
            s.disconnect(&mut e).unwrap();
            assert!(!s.pointer_negotiated());
            assert_eq!(s.pointer_permissions(), Default::default());
        }
    }

    #[test]
    fn revision_19_keeps_its_welcome_its_limits_and_its_commits() {
        let (mut s, mut e) = base();
        if !prepare_if_supported(&mut s) {
            return;
        }
        authorize(&mut s, std::process::id());
        reserve(&mut s, &mut e, 1, ContentStoreProfile::Legacy);
        s.begin_popout_negotiation(&e, 1, WAIT, POLICY).unwrap();
        // The pointer bit is no part of revision 19.
        assert!(
            s.select_negotiation(&mut e, 1, POLICY, offer(19, 19, POINTER))
                .is_err()
        );
        let limits = s.reserved_limits.clone().unwrap();
        let (welcome, bytes, refused) = connect(&mut s, &mut e, 19, BASE, |peer| {
            // Revision 20 puts the flags in a word that must be zero here, so
            // without any the commit is one of revision 19.
            let mut id = 1;
            // The acknowledgement is an unknown kind, as it always was here.
            assert_eq!(try_bytes(peer, &mut id, ack()), Some(22));
            [1, 2, 4, 8, 18, 34, 64, 0].map(|flags| try_flags(peer, &mut id, flags))
        });
        assert_eq!(
            (welcome.selected_revision, welcome.capabilities),
            (19, BASE | 2)
        );
        let header = ShellFileHeader {
            kind: ShellFileKind::Limits,
            connection_epoch: 1,
            submission_id: 0,
            sequence: 0,
        };
        assert_eq!(bytes, encode_shell_file_limits(header, limits).unwrap());
        assert_eq!(refused[..7], [Some(22); 7]);
        assert_eq!(refused[7], None);
        assert!(!s.pointer_negotiated());
        assert_eq!(s.pointer_permissions(), Default::default());
        s.disconnect(&mut e).unwrap();
    }

    #[test]
    fn one_past_either_ceiling_cannot_be_reserved() {
        for (targets, popout, ok) in [(128, 2048, true), (129, 2048, false), (128, 2049, false)] {
            let (mut s, mut e) = base();
            let mut limits = raised(1);
            limits.max_candidate_targets = targets;
            limits.max_popout_extent_px = popout;
            assert_eq!(s.reserve_content(&mut e, limits).is_ok(), ok);
        }
    }
}
