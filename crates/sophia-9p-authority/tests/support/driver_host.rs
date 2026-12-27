//! A host program's grant: the windows that the owner shares, and nothing of
//! what a confined driver may do has changed beside it.
use super::*;
use sophia_9p_authority::driver::Launched;
use sophia_protocol::NamespaceProfile;

const DENIED: std::io::ErrorKind = std::io::ErrorKind::PermissionDenied;

fn host(id: u64) -> sophia_protocol::ClientAdmissionContext {
    let mut host = admission(id);
    host.namespace.id = NamespaceId::from_raw(9);
    host.namespace.profile = NamespaceProfile::ClassicShared;
    host
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(10)
}

fn in_namespace(client: u64, namespace: u64) -> Target {
    let mut application = admission(client);
    application.namespace.id = NamespaceId::from_raw(namespace);
    Target {
        application,
        surface: SurfaceId::new(client as u32, 1),
    }
}

/// One attached host program. No window is shared yet.
fn attached() -> (Peer, Grant) {
    let (mut s, first, ..) = setup();
    s.close_grant(first).unwrap();
    s.allow(host(6).namespace.id, true).unwrap();
    let (c, server) = UnixStream::pair().unwrap();
    c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let grant = s.admit_host(host(6), soon(), server).unwrap();
    let mut p = Peer { s, c };
    p.ok(&tversion());
    p.ok(&tattach(0, b"", b"", NOFID));
    (p, grant)
}

/// Fid 8 is the directory of windows, which is not open.
fn unknown(p: &mut Peer, name: &str) {
    p.err(&walk(8, 9, &[name]), Errno::ENOENT);
}

#[test]
fn only_a_host_program_that_the_owner_switched_on_is_admitted_and_only_one() {
    let (mut s, ..) = setup();
    let admit = |s: &mut DriverService, driver, end| {
        let (c, server) = UnixStream::pair().unwrap();
        s.admit_host(driver, end, server).map(|grant| (grant, c))
    };
    assert_eq!(admit(&mut s, host(6), soon()).unwrap_err().kind(), DENIED);
    s.allow(host(6).namespace.id, true).unwrap();
    let mut confined = host(6);
    confined.namespace.profile = NamespaceProfile::Confined;
    let mut stale = host(6);
    stale.auth_provenance.session_generation = 2;
    for (driver, end) in [
        (confined, soon()),
        (stale, soon()),
        (host(6), Instant::now()),
    ] {
        assert_eq!(admit(&mut s, driver, end).unwrap_err().kind(), DENIED);
    }
    let (grant, _c) = admit(&mut s, host(6), soon()).unwrap();
    let second = admit(&mut s, host(7), soon()).unwrap_err();
    assert_eq!(second.kind(), std::io::ErrorKind::AlreadyExists);
    s.close_grant(grant).unwrap();
    let (next, _c) = admit(&mut s, host(7), soon()).unwrap();
    s.lock();
    s.set_active(true);
    let window = s.register(in_namespace(8, 8)).unwrap();
    assert_eq!(s.share(next, window), Err(Errno::ESTALE));
}

#[test]
fn a_window_outside_the_set_is_refused_by_name_by_number_and_after_reuse() {
    let (mut p, grant) = attached();
    p.ok(&walk(0, 8, &["inject"]));
    p.ok(&walk(0, 1, &["inject"]));
    p.ok(&tlopen(1, 0));
    assert_eq!(p.ok(&treaddir(1)), [0; 4]);

    let shared = p.s.register_native(in_namespace(7, 7)).unwrap();
    // One beside it in the same namespace, and one that is not exclusive.
    let sibling = p.s.register_native(Target {
        surface: SurfaceId::new(70, 1),
        ..in_namespace(7, 7)
    });
    let sibling = sibling.unwrap();
    let ordinary = p.s.register(in_namespace(8, 8)).unwrap();
    for window in [shared, sibling, ordinary] {
        unknown(&mut p, &window.name());
    }
    p.s.share(grant, shared).unwrap();
    let list = p.ok(&treaddir(1));
    assert_eq!(&list[28..], shared.name().as_bytes());
    p.open(2, shared);
    p.s.describe(shared, "focus-demo 640 480".into());
    p.s.describe(sibling, "other".into());
    p.ok(&walk(0, 4, &["windows"]));
    p.err(&tlopen(4, 2), Errno::EACCES);
    p.ok(&tlopen(4, 0));
    assert_eq!(
        &p.ok(&io_request(116, 4, 64, &[]))[4..],
        format!("{} focus-demo 640 480\n", shared.name()).as_bytes()
    );

    // By name, and by every number close to the one it was given.
    let number = u64::from_str_radix(&shared.name(), 16).unwrap();
    for window in [sibling, ordinary] {
        unknown(&mut p, &window.name());
    }
    for near in (number.saturating_sub(64)..number + 64).filter(|n| *n != number) {
        unknown(&mut p, &format!("{near:016x}"));
    }
    for other in ["..", "", "1", "0000000000000000", "ffffffffffffffff"] {
        p.send(&walk(8, 9, &[other, "input"]));
        let (kind, body) = p.reply();
        // The parent of the list is the root, which has no such file.
        assert!(kind == RLERROR || body[..2] == [1, 0], "{other}: {body:?}");
    }

    // The same application and surface come back, but the window is another.
    p.ok(&io_request(118, 2, 16, &KEY));
    p.s.retire(shared);
    let again = p.s.register_native(in_namespace(7, 7)).unwrap();
    assert_ne!(again, shared);
    p.err(&io_request(118, 2, 16, &KEY), Errno::ESTALE);
    p.err(&tgetattr(2), Errno::ESTALE);
    assert_eq!(p.ok(&io_request(116, 4, 64, &[])), [0; 4]);
    unknown(&mut p, &shared.name());
    unknown(&mut p, &again.name());
    assert_eq!(p.ok(&treaddir(1)), [0; 4]);
    assert_eq!(p.s.share(grant, shared), Err(Errno::ENOENT));
    assert!(p.s.next_event(again).is_none() && p.s.commit_next(&Scene).is_none());
    p.s.share(grant, again).unwrap();
    p.open(3, again);
    p.err(&tgetattr(2), Errno::ESTALE);
}

#[test]
fn input_reaches_the_shared_window_alone_and_comes_up_with_the_grant() {
    let (mut p, grant) = attached();
    p.s.allow(target().application.namespace.id, true).unwrap();
    // `Scene` shows this target alone. `setup` has it as an ordinary window.
    let native = Target {
        surface: SurfaceId::new(1, 2),
        ..target()
    };
    let w = p.s.register_native(native).unwrap();
    p.s.share(grant, w).unwrap();
    p.open(2, w);
    struct Shows(Target);
    impl Presented for Shows {
        fn keyboard(&self, _: SeatId) -> Option<Target> {
            Some(self.0)
        }
        fn protected(&self, _: Target, _: InputEventKind) -> bool {
            false
        }
        fn pointer(
            &self,
            _: Target,
            _: &sophia_protocol::RoutedInputRequest,
            _: bool,
        ) -> Option<Point> {
            None
        }
    }
    let pressed = |p: &mut Peer, scene: &Shows| {
        p.ok(&io_request(118, 2, 16, &KEY));
        let mut sent = 0;
        let outcome = p.s.commit_native(scene, w, native, |_| {
            sent += 1;
            Ok(())
        });
        p.ok(&io_request(116, 2, 16, &[]));
        (outcome, sent)
    };
    let elsewhere = Shows(target());
    assert_eq!(
        pressed(&mut p, &elsewhere),
        (Some(Outcome::NotTargetable), 0)
    );
    assert_eq!(pressed(&mut p, &Shows(native)), (Some(Outcome::Applied), 1));
    // No other driver gets an exclusive window that is shared.
    struct Live;
    impl sophia_9p_authority::driver::DriverFence for Live {
        fn with_live(&self, action: &mut dyn FnMut()) {
            action();
        }
    }
    let mut driver = admission(3);
    driver.namespace.id = NamespaceId::from_raw(5);
    let (_c, server) = UnixStream::pair().unwrap();
    let ns = target().application.namespace.id;
    let other =
        p.s.admit_window(driver, ns, w, soon(), server, Box::new(Live))
            .unwrap_err();
    assert_eq!(other.kind(), std::io::ErrorKind::AlreadyExists);
    p.s.revoke(grant);
    let up = p.s.next_event(w).unwrap();
    assert!(matches!(
        up.kind,
        InputEventKind::Key { pressed: false, .. }
    ));
    assert!(p.s.next_event(w).is_none());
    p.err(&tgetattr(2), Errno::ESTALE);
}

#[test]
fn one_launch_at_a_time_and_its_answer_is_for_the_asking_open() {
    let (mut p, grant) = attached();
    for fid in [2, 3] {
        p.ok(&walk(0, fid, &["launch"]));
        p.ok(&tlopen(fid, 2));
    }
    let ask = |fid, name: &[u8]| io_request(118, fid, name.len() as u32, name);
    let read = |fid| io_request(116, fid, 64, &[]);
    for invalid in [&b""[..], b"a\n", b"\xff", &[b'a'; 257]] {
        p.err(&ask(2, invalid), Errno::EINVAL);
    }
    assert_eq!(p.s.take_launch(), None);
    p.ok(&ask(2, b"focus-demo"));
    p.err(&ask(3, b"focus-demo"), Errno::EAGAIN);
    assert_eq!(p.s.take_launch(), Some((grant, "focus-demo".into())));
    assert_eq!(p.s.take_launch(), None);
    p.err(&ask(2, b"focus-demo"), Errno::EAGAIN);
    p.s.launched(grant, Launched::Busy);
    assert_eq!(p.ok(&read(3)), [0; 4]);
    assert_eq!(&p.ok(&read(2))[4..], b"busy\n");
    assert_eq!(p.ok(&read(2)), [0; 4]);
    // An answer that nobody waits for is dropped, and the next one is not it.
    p.ok(&ask(2, b"one"));
    p.s.take_launch().unwrap();
    p.ok(&frame(120, &2u32.to_le_bytes()));
    p.err(&ask(3, b"two"), Errno::EAGAIN);
    p.s.launched(grant, Launched::Started);
    p.ok(&ask(3, b"two"));
    assert_eq!(p.s.take_launch().unwrap().1, "two");
    p.s.set_active(false);
    p.s.launched(grant, Launched::NotListed);
    assert_eq!(&p.ok(&read(3))[4..], b"not-listed\n");
    p.err(&ask(3, b"three"), Errno::EACCES);
    p.s.set_active(true);
    p.ok(&ask(3, b"four"));
    p.s.revoke(grant);
    assert_eq!(p.s.take_launch(), None);
}

/// What a confined driver was told at 588822eee, before a host program could
/// have a grant. `W` stands for the window, whose number differs in each run.
const BEFORE: &[&str] = &[
    "101 0020000008003950323030302e4c",
    "7 0d000000",
    "105 80000000000400000000000000",
    "7 10000000",
    "111 0000",
    "25 030300000000000080000000000400000000000000404100000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "7 15000000",
    "13 80000000000400000000000000e81f0000",
    "41 1e000000800000000005000000000000000100000000000000040600696e6a656374",
    "7 02000000",
    "111 010080000000000500000000000000",
    "111 010080000000000500000000000000",
    "13 80000000000500000000000000e81f0000",
    "41 28000000[W listed]041000W",
    "111 020080000000000500000000000000[W]",
    "13 [W]e81f0000",
    "41 1d000000[W input]0100000000000000080500696e707574",
    "111 030080000000000500000000000000[W][W input]",
    "25 0303000000000000[W input]808100000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "7 0d000000",
    "13 [W input]e81f0000",
    "7 16000000",
    "119 10000000",
    "7 0b000000",
    "7 16000000",
    "117 1000000001000000000000000100000000000000",
    "117 00000000",
    "119 10000000",
    "117 1000000002000000000000000100000000000000",
    "7 09000000",
    "7 15000000",
    "121 ",
    "7 09000000",
];

fn confined(p: &mut Peer, w: Window, hidden: Window) -> Vec<String> {
    let number = u64::from_str_radix(&w.name(), 16).unwrap();
    let directory = [&[0x80, 0, 0, 0, 0][..], &(number * 4 + 2).to_le_bytes()].concat();
    let file = [&[0, 0, 0, 0, 0][..], &(number * 4 + 3).to_le_bytes()].concat();
    let listed = [&directory[..], &number.to_le_bytes()].concat();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let up = [16, 0, 1, 0, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let name = w.name();
    let requests = [
        tversion(),
        tattach(0, b"", b"4", NOFID),
        tattach(0, b"", b"", NOFID),
        tattach(1, b"", b"", NOFID),
        walk(0, 1, &[]),
        tgetattr(1),
        tlopen(1, 2),
        tlopen(1, 0),
        treaddir(1),
        walk(0, 2, &["launch"]),
        walk(0, 2, &["inject", &hidden.name()]),
        walk(0, 2, &["inject"]),
        tlopen(2, 0),
        treaddir(2),
        walk(0, 3, &["inject", &name]),
        tlopen(3, 0),
        treaddir(3),
        walk(0, 4, &["inject", &name, "input"]),
        tgetattr(4),
        tlopen(4, 0),
        tlopen(4, 2),
        io_request(118, 4, 15, &KEY[..15]),
        io_request(118, 4, 16, &KEY),
        io_request(118, 4, 16, &KEY),
        io_request(116, 4, 15, &[]),
        io_request(116, 4, 16, &[]),
        io_request(116, 4, 16, &[]),
        io_request(118, 4, 16, &up),
        io_request(116, 4, 16, &[]),
        io_request(118, 1, 16, &KEY),
        io_request(116, 1, 16, &[]),
        frame(120, &4u32.to_le_bytes()),
        tgetattr(4),
    ];
    let mut told = Vec::new();
    for request in requests {
        p.send(&request);
        if request[4] == 118 {
            p.s.commit_next(&Scene);
        }
        let (kind, body) = p.reply();
        let body = hex(&body)
            .replace(&hex(name.as_bytes()), "W")
            .replace(&hex(&listed), "[W listed]")
            .replace(&hex(&directory), "[W]")
            .replace(&hex(&file), "[W input]");
        told.push(format!("{kind} {body}"));
    }
    told
}

#[test]
fn a_confined_driver_is_told_byte_for_byte_what_it_was_before() {
    for beside in [false, true] {
        let (mut s, _, w, hidden, c) = setup();
        c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut agent = None;
        if beside {
            s.allow(host(6).namespace.id, true).unwrap();
            let (kept, server) = UnixStream::pair().unwrap();
            let grant = s.admit_host(host(6), soon(), server).unwrap();
            s.share(grant, hidden).unwrap();
            let native = s.register_native(in_namespace(7, 3)).unwrap();
            s.share(grant, native).unwrap();
            agent = Some(kept);
        }
        let told = confined(&mut Peer { s, c }, w, hidden);
        assert_eq!(told, BEFORE, "beside a host program: {beside}");
        drop(agent);
    }
}
