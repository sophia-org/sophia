//! One connection, two windows and two real helpers. When one helper dies or
//! stalls, only its window may end. Run in the disposable guest by
//! tools/probes/t461/linux/pull/window_failure.sh.
use crate::namespace_launch::{
    image_budget::ImageBudget,
    images::{ApplicationImages, ImageEvent},
    pressure::{self, Role},
};
use rustix::net::{
    AddressFamily, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SocketFlags, SocketType,
    recvmsg, socketpair,
};
use rustix::process::{Pid, Signal, kill_process};
use sophia_9p::{
    AttachContext, Connection, ConnectionId, Errno, Fid, Limits, ReadOutcome,
    authentication::Attempt,
};
use sophia_9p_authority::windows::{ImagePath, PixelGrant, WindowExport};
use sophia_protocol::application_files::{
    AppReply, AppRequest, WindowAck, WindowEnd, WindowEvent, WindowName,
};
use sophia_protocol::pixel_ring::{Channel, Epochs};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    ContentReason, NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile,
    ShellContentRecord, SurfaceId, shell_files::decode_shell_file_resource_status,
};
use sophia_runtime::authenticated_files::{AuthenticatedFiles, FileAuthentication};
use sophia_runtime::{EngineInstance, WindowImageRef};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::IoSliceMut;
use std::os::fd::OwnedFd;
use std::os::unix::fs::FileExt;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::time::{Duration, Instant};

#[allow(dead_code, reason = "shared with the authority crate's tests")]
#[path = "../../../sophia-9p-authority/tests/support/window_application.rs"]
mod application;
use application::Application;

type Answer = Result<Vec<u8>, u32>;
const ID: ConnectionId = ConnectionId(1);
const LIMIT: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(1);
const SIZE: (u32, u32) = (320, 200);
const WHOLE: [i32; 4] = [0, 0, 320, 200];
const BYTES: usize = 320 * 200 * 4;
/// One extent on whole pages, with its bookkeeping page.
const EXTENT: u64 = (BYTES as u64).next_multiple_of(4096) + 4096;
const ESTALE: u32 = 116;

fn admission(_: u64) -> ClientAdmissionContext {
    let namespace = NamespaceContext::new(
        NamespaceId::from_raw(3),
        NamespaceProfile::Confined,
        NamespaceCapabilities::NONE,
    );
    ClientAdmissionContext::new(
        ClientAdmissionId::from_raw(1),
        namespace.unwrap(),
        ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1).unwrap(),
    )
    .unwrap()
}

fn grant() -> PixelGrant {
    let mut endpoint = [0; 64];
    endpoint[..10].copy_from_slice(b"image.sock");
    PixelGrant::new(Channel {
        serial: 0,
        epochs: Epochs {
            connection_epoch: 101,
            content_grant_epoch: 102,
            channel_generation: 103,
        },
        max_slot_bytes: 33_177_600,
        max_grant_bytes: 268_435_456,
        max_width: 3840,
        max_height: 2160,
        max_slots: 2,
        hello_timeout_ms: 500,
        validation_timeout_ms: 200,
        endpoint_length: 10,
        endpoint,
    })
    .unwrap()
    .with_pull()
}

fn word(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn picture(frame: u64) -> Vec<u8> {
    [frame as u8, 72, 165, 255].repeat(BYTES / 4)
}

/// The state of each live or unreaped helper that this process started.
fn helpers() -> BTreeMap<u32, char> {
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|entry| {
            let pid = entry.unwrap().file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let (name, rest) = stat.rsplit_once(") ")?;
            let mut rest = rest.split(' ');
            let state = rest.next()?.chars().next()?;
            (name.ends_with("(sophia-intake") && rest.next()? == me).then_some((pid, state))
        })
        .collect()
}

fn signal(pid: u32, signal: Signal, state: char) {
    kill_process(Pid::from_raw(pid as i32).unwrap(), signal).unwrap();
    let end = Instant::now() + LIMIT;
    while helpers().get(&pid) != Some(&state) {
        assert!(Instant::now() < end, "helper {pid} never reached {state}");
        std::thread::sleep(TICK);
    }
}

struct Window {
    name: WindowName,
    events: u32,
    pull: u32,
    helper: u32,
    source: File,
    discovery: Vec<u8>,
    sequence: u64,
}

struct Trial {
    app: Application,
    images: ApplicationImages,
    account: ImageBudget,
    channel: OwnedFd,
    accepted: BTreeMap<WindowName, (u64, WindowImageRef)>,
    closed: Vec<WindowName>,
    requests: u64,
}

impl Trial {
    fn new() -> Self {
        let grant = grant();
        let mut app = Application::new(ImagePath::Granted(grant));
        app.auth(9).unwrap();
        app.attach(0, 9).unwrap();
        app.open_app(0, 1).unwrap();
        let account = ImageBudget::new(64 << 20);
        let mut surfaces = 0;
        let mut images = ApplicationImages::new(
            grant,
            &account,
            EngineInstance::next().unwrap(),
            Box::new(move || {
                surfaces += 1;
                SurfaceId::new(surfaces, 1)
            }),
            Arc::new(|| {}),
        );
        let (host, channel) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        images.opened(app.files.files_mut(), ID, host);
        assert!(images.is_open());
        Self {
            app,
            images,
            account,
            channel,
            accepted: BTreeMap::new(),
            closed: Vec::new(),
            requests: 0,
        }
    }

    /// What the serving thread does in each round: the work, the waiting
    /// reads, then the descriptors for its next poll.
    fn turn(&mut self) {
        let events = self
            .images
            .pull_turn(&mut self.app.files, ID)
            .expect("one window's helper ended the whole connection");
        for event in events {
            match event {
                ImageEvent::Accepted(name, image) => {
                    let frame = image.layout().frame;
                    self.accepted.insert(name, (frame, image));
                }
                ImageEvent::Closed(name, _) => self.closed.push(name),
                _ => {}
            }
        }
        self.app.wire.retry_waiting(&mut self.app.files).unwrap();
        self.reads_polled();
    }

    /// The outstanding reads that the serving thread would poll now.
    fn reads_polled(&self) -> usize {
        let mut fds = Vec::new();
        self.images.pull_interest(&mut fds);
        fds.len()
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + LIMIT;
        while !done(self) {
            assert!(Instant::now() < end, "never {what}");
            self.turn();
            std::thread::sleep(TICK);
        }
    }

    fn open(&mut self, fid: u32, path: &[&[u8]], flags: u32) {
        let mut body = [0u32.to_le_bytes(), fid.to_le_bytes()].concat();
        body.extend((path.len() as u16).to_le_bytes());
        for part in path {
            body.extend((part.len() as u16).to_le_bytes());
            body.extend(*part);
        }
        let walked = self.app.ask(110, &body).unwrap();
        assert_eq!(walked[..2], (path.len() as u16).to_le_bytes());
        self.app
            .ask(12, &[fid.to_le_bytes(), flags.to_le_bytes()].concat())
            .unwrap();
    }

    fn write(&mut self, fid: u32, bytes: &[u8]) {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend((bytes.len() as u32).to_le_bytes());
        body.extend(bytes);
        self.app.ask(118, &body).unwrap();
    }

    /// The read may wait. Serve turns until it is answered.
    fn read(&mut self, fid: u32) -> Answer {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend(4096u32.to_le_bytes());
        self.app.send(116, &body);
        self.until("answered", |t| !t.app.wire.output().is_empty());
        let reply = self.app.wire.output().to_vec();
        self.app.wire.sent(reply.len());
        if reply[4] == 7 {
            return Err(u32::from_le_bytes(reply[7..11].try_into().unwrap()));
        }
        Ok(reply[11..].to_vec())
    }

    fn window(&mut self) -> Window {
        self.requests += 1;
        let create = AppRequest::Create {
            request: self.requests,
            width: 0,
            height: 0,
        };
        self.write(1, &create.encode().unwrap());
        let reply = AppReply::decode(&self.read(1).unwrap()).unwrap();
        let AppReply::Created { window: name, .. } = reply else {
            panic!("no window: {reply:?}")
        };
        let [events, pull] = [10, 11].map(|n| n + 10 * self.requests as u32);
        self.open(events, &[b"windows", name.as_bytes(), b"events"], 2);
        assert!(self.app.files.files_mut().configure(ID, name, SIZE, 120));
        self.read(events).unwrap();
        let before: BTreeSet<_> = helpers().into_keys().collect();
        self.write(events, &WindowAck { serial: 1 }.encode().unwrap());
        let mut got = None;
        self.until("given a source", |t| {
            got = t.receive();
            got.is_some()
        });
        let (source, discovery) = got.unwrap();
        let new: Vec<_> = helpers()
            .into_keys()
            .filter(|pid| !before.contains(pid))
            .collect();
        let [helper] = new[..] else {
            panic!("one helper for each window: {new:?}")
        };
        self.open(pull, &[b"windows", name.as_bytes(), b"pixel-pull-v1"], 2);
        assert_eq!(self.read(pull).unwrap(), discovery);
        Window {
            name,
            events,
            pull,
            helper,
            source,
            discovery,
            sequence: 0,
        }
    }

    fn receive(&self) -> Option<(File, Vec<u8>)> {
        let mut packet = [0; 89];
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let flags = RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC;
        let got = recvmsg(
            &self.channel,
            &mut [IoSliceMut::new(&mut packet)],
            &mut control,
            flags,
        );
        if got.as_ref().err() == Some(&rustix::io::Errno::AGAIN) {
            return None;
        }
        assert_eq!(got.unwrap().bytes, 88);
        let fd = control.drain().find_map(|message| match message {
            RecvAncillaryMessage::ScmRights(mut fds) => fds.next(),
            _ => None,
        });
        Some((fd.unwrap().into(), packet[..88].to_vec()))
    }

    fn offer(&mut self, w: &Window, frame: u64, damage: [i32; 4]) {
        w.source.write_all_at(&picture(frame), 0).unwrap();
        let mut offer = b"SP1O".to_vec();
        offer.extend(128u32.to_le_bytes());
        offer.extend(&w.discovery[8..32]);
        for v in [frame, 1, frame] {
            offer.extend(v.to_le_bytes());
        }
        offer.extend(&w.discovery[40..72]);
        offer.extend(1u64.to_le_bytes());
        for v in [WHOLE[2], WHOLE[3], WHOLE[2] * 4, 1] {
            offer.extend(v.to_le_bytes());
        }
        offer.extend(damage.map(i32::to_le_bytes).as_flattened());
        self.write(w.pull, &offer);
    }

    /// The next reply about `frame`, with the sequence that must follow.
    fn event(&mut self, w: &mut Window, magic: &[u8; 4], frame: u64) -> Vec<u8> {
        let b = self.read(w.pull).unwrap();
        w.sequence += 1;
        assert_eq!((&b[..4], b.len()), (&magic[..], 96));
        assert_eq!(
            [32, 40, 48, 56].map(|at| word(&b, at)),
            [w.sequence, frame, 1, frame]
        );
        b
    }

    fn settled(&mut self, w: &mut Window, frame: u64, reason: ContentReason) {
        let b = self.read(w.pull).unwrap();
        w.sequence += 1;
        assert_eq!((b.len(), word(&b, 24)), (88, w.sequence));
        let record = decode_shell_file_resource_status(&b).unwrap();
        let ShellContentRecord::ResourceStatus(s) = record.record else {
            unreachable!()
        };
        assert_eq!((s.resource.id, s.resource.generation), (1, frame));
        assert_eq!(s.reason, reason as u16);
        let accepted = reason == ContentReason::None;
        assert_eq!(s.admitted_bytes, if accepted { BYTES as u64 } else { 0 });
        let release = self.event(w, b"SP1R", frame);
        assert_eq!(word(&release, 88), reason as u64);
    }

    /// Offer, read and publish one frame. Returns the area that was read.
    fn draw_area(&mut self, w: &mut Window, frame: u64, damage: [i32; 4]) -> [i32; 4] {
        self.offer(w, frame, damage);
        let q = self.event(w, b"SP1Q", frame);
        self.settled(w, frame, ContentReason::None);
        let (shown, image) = &self.accepted[&w.name];
        assert_eq!(*shown, frame);
        assert_eq!(image.bytes(), picture(frame));
        std::array::from_fn(|i| i32::from_le_bytes(q[64 + 4 * i..68 + 4 * i].try_into().unwrap()))
    }

    fn draw(&mut self, w: &mut Window, frame: u64) {
        assert_eq!(self.draw_area(w, frame, WHOLE), WHOLE);
    }

    /// The connection ends, and every helper is reaped by this process.
    fn finish(self) {
        drop(self);
        let end = Instant::now() + LIMIT;
        while !helpers().is_empty() {
            assert!(Instant::now() < end, "unreaped: {:?}", helpers());
            std::thread::sleep(TICK);
        }
    }

    fn used(&mut self, bytes: u64) {
        self.until("settled", |t| {
            t.account.check_disposals();
            t.account.used() == bytes
        });
    }
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    /// It dies with a read issued: Link from the turn.
    Killed,
    /// It is stopped past the deadline: Deadline from the turn.
    Stalled,
    /// It died between frames: Link from the dispatch.
    Idle,
}

fn exercise(fault: Fault) {
    let mut t = Trial::new();
    let mut sibling = t.window();
    let mut failing = t.window();
    t.draw(&mut sibling, 1);
    t.draw(&mut failing, 1);
    let (_, held) = t.accepted.remove(&failing.name).unwrap();
    t.used(6 * EXTENT);

    match fault {
        Fault::Idle => {
            signal(failing.helper, Signal::KILL, 'Z');
            t.draw(&mut sibling, 2);
            t.offer(&failing, 2, WHOLE);
        }
        Fault::Killed | Fault::Stalled => {
            signal(failing.helper, Signal::STOP, 'T');
            t.offer(&failing, 2, WHOLE);
            t.event(&mut failing, b"SP1Q", 2);
            // Its neighbour completes a frame while that read is outstanding.
            t.draw(&mut sibling, 2);
            assert!(t.closed.is_empty());
            if matches!(fault, Fault::Killed) {
                signal(failing.helper, Signal::KILL, 'Z');
            }
            // The serving thread polls between the turn that fails the read
            // and the turn that closes the window. The receiver is gone then.
            assert_eq!(t.reads_polled(), 1);
            t.until("failed", |t| t.reads_polled() == 0);
            assert!(t.closed.is_empty(), "polled only after the window closed");
        }
    }
    let name = failing.name;
    t.until("ended", |t| t.closed == [name]);
    let end = WindowEvent::decode(&t.read(failing.events).unwrap()).unwrap();
    assert!(
        matches!(
            end,
            WindowEvent::End {
                cause: WindowEnd::Budget,
                ..
            }
        ),
        "{end:?}"
    );
    let retired = AppReply::decode(&t.read(1).unwrap()).unwrap();
    assert!(
        matches!(retired, AppReply::Retired { window, cause: WindowEnd::Budget, .. } if window == name),
        "{retired:?}"
    );
    // The loan is uncertain. Neither a status nor a release may return it.
    assert_eq!(t.read(failing.pull), Err(ESTALE));
    assert!(!t.accepted.contains_key(&name));

    for frame in 3..=8 {
        t.draw(&mut sibling, frame);
    }
    // The producer still has its source, so that charge stays. The two
    // destinations end with the helper and the last reader.
    failing.source.write_all_at(&picture(99), 0).unwrap();
    t.used(5 * EXTENT);
    assert!(!helpers().contains_key(&failing.helper));
    assert!(helpers().contains_key(&sibling.helper));
    assert_eq!(held.bytes(), picture(1));
    drop(held);
    t.used(4 * EXTENT);

    // The same connection can still open and draw a new window.
    let mut next = t.window();
    t.draw(&mut next, 1);
    t.draw(&mut sibling, 9);
    assert_eq!(t.closed, [name]);
    t.finish();
    println!("window-failure fault={fault:?} ended=1 sibling=9 reopened=1 source=kept");
}

/// A renderer holds frame 1 and frame 2 is current, so offer 3 has no spare.
/// At its deadline it is cancelled before any read was requested. Its number
/// is spent, its source is free again and the window goes on.
#[test]
#[ignore = "needs the disposable guest and its helper"]
fn waiting_offer_is_cancelled_and_its_source_reused() {
    let mut t = Trial::new();
    let mut sibling = t.window();
    let mut busy = t.window();
    t.draw(&mut sibling, 1);
    t.draw(&mut busy, 1);
    let (_, held) = t.accepted.remove(&busy.name).unwrap();
    t.draw(&mut busy, 2);

    let at = Instant::now();
    t.offer(&busy, 3, WHOLE);
    t.draw(&mut sibling, 2);
    // The first reply is the status. A read request would fail to decode here.
    t.settled(&mut busy, 3, ContentReason::Cancelled);
    assert!(at.elapsed() >= Duration::from_millis(200));
    assert!(t.closed.is_empty());
    assert_eq!(t.accepted[&busy.name].0, 2);
    assert_eq!(t.accepted[&busy.name].1.bytes(), picture(2));
    assert_eq!(held.bytes(), picture(1));
    t.used(6 * EXTENT);

    drop(held);
    // The skipped frame changed everything, so a small damage is not enough.
    assert_eq!(t.draw_area(&mut busy, 4, [8, 8, 16, 16]), WHOLE);
    t.draw(&mut busy, 5);
    t.draw(&mut sibling, 3);
    assert!(helpers().contains_key(&busy.helper));
    t.finish();
    println!("window-cancel offer=3 sent=0 next=4 repaired=whole sibling=3");
}

/// The helper's group comes within 5% of its limit, as the real monitor reads
/// it. A destination is spare, so only that can stop the next read. Runs in a
/// process of its own: the monitor stays for the life of the process.
#[test]
#[ignore = "needs the disposable guest and its helper group"]
fn measured_pressure_cancels_before_a_read() {
    const LEAF: &str = "/cg/lab/owner/intake";
    let file = |name: &str| format!("{LEAF}/{name}");
    assert_eq!(std::env::var("SOPHIA_INTAKE_CGROUP_ROOT").unwrap(), LEAF);
    pressure::initialize().unwrap();
    let mut t = Trial::new();
    let mut w = t.window();
    let member = std::fs::read_to_string(file("cgroup.procs")).unwrap();
    assert_eq!(member.trim(), w.helper.to_string());
    // The same offers are read while the monitor sees no pressure.
    t.draw(&mut w, 1);
    t.draw(&mut w, 2);
    assert!(!pressure::stop_new_reads(Role::Native));

    let used: u64 = std::fs::read_to_string(file("memory.current"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(used > 0);
    // Just above the use, so that the helper is not throttled by it.
    std::fs::write(file("memory.high"), (used * 103 / 100).to_string()).unwrap();
    t.until("critical", |_| pressure::stop_new_reads(Role::Native));
    let at = Instant::now();
    t.offer(&w, 3, WHOLE);
    t.settled(&mut w, 3, ContentReason::Cancelled);
    assert!(
        at.elapsed() < Duration::from_millis(200),
        "met its deadline"
    );
    assert_eq!(t.accepted[&w.name].0, 2);

    let eased = Instant::now();
    std::fs::write(file("memory.high"), "max").unwrap();
    // One lower reading is not recovery.
    t.offer(&w, 4, WHOLE);
    t.settled(&mut w, 4, ContentReason::Cancelled);
    t.until("quiet", |_| !pressure::stop_new_reads(Role::Native));
    // The first of the four ticks can follow at once, three periods remain.
    let quiet = eased.elapsed();
    assert!(
        quiet >= Duration::from_millis(750),
        "recovered in {quiet:?}"
    );
    assert_eq!(t.accepted[&w.name].1.bytes(), picture(2));
    assert!(t.closed.is_empty() && helpers().contains_key(&w.helper));
    assert_eq!(t.draw_area(&mut w, 5, [8, 8, 16, 16]), WHOLE);
    let events = std::fs::read_to_string(file("memory.events")).unwrap();
    let high = events.lines().find(|l| l.starts_with("high ")).unwrap();
    t.finish();
    println!(
        "window-pressure cancelled=3,4 sent=0 next=5 repaired=whole quiet_ms={} throttle={high:?}",
        quiet.as_millis()
    );
}

#[test]
#[ignore = "needs the disposable guest and its helper"]
fn killed_helper_ends_one_window() {
    exercise(Fault::Killed);
}

#[test]
#[ignore = "needs the disposable guest and its helper"]
fn stalled_helper_ends_one_window() {
    exercise(Fault::Stalled);
}

#[test]
#[ignore = "needs the disposable guest and its helper"]
fn helper_dead_before_an_offer_ends_one_window() {
    exercise(Fault::Idle);
}
