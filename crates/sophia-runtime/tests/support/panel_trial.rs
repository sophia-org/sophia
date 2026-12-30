#![cfg(test)]
//! Drive the normal authenticated shell export with a supplied owner and
//! negotiation outcome. No Session policy, display grant or real login.
use super::export::transfer::{CAPABILITIES, Site, Supplied, TransferFault};
use super::*;
use crate::EngineInstance;
use crate::image_budget::ImageBudget;
use crate::private_transfer::{PanelBudget, Step};
use crate::resident_slot::resident_test_slot;
use sophia_9p::Errno;
use sophia_9p_client::pipeline::{Pipeline, PipelineLimits, Reply};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    ContentGrant, ContentLimits, NamespaceCapabilities, NamespaceContext, NamespaceId,
    NamespaceProfile, Size, SurfaceId,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// The supplied afid authority, whose side-channel verdict a test can revoke
/// without touching the 9P wire the peer is parked on.
struct Factory(Arc<AtomicBool>, Arc<std::sync::atomic::AtomicUsize>);
struct Owner {
    connection: sophia_9p::ConnectionId,
    admitted: bool,
    live: Arc<AtomicBool>,
    checks_left: Arc<std::sync::atomic::AtomicUsize>,
}
impl crate::authenticated_files::FileAuthenticationFactory for Factory {
    fn create(
        &mut self,
        connection: sophia_9p::ConnectionId,
        _: Instant,
        _: sophia_9p::unix::Wake,
    ) -> Result<Box<dyn crate::authenticated_files::FileAuthentication>, sophia_9p::Errno> {
        Ok(Box::new(Owner {
            connection,
            admitted: false,
            live: self.0.clone(),
            checks_left: self.1.clone(),
        }))
    }
}
impl crate::authenticated_files::FileAuthentication for Owner {
    fn claims(&self, context: &sophia_9p::AttachContext<'_>) -> Result<(), sophia_9p::Errno> {
        if context.connection == self.connection
            && context.uname == b"shell"
            && context.aname == b"bar"
        {
            Ok(())
        } else {
            Err(sophia_9p::Errno::EACCES)
        }
    }
    fn begin(
        &mut self,
        afid: sophia_9p::Fid,
        _: Instant,
    ) -> Result<sophia_9p::authentication::Attempt, sophia_9p::Errno> {
        Ok(sophia_9p::authentication::Attempt {
            server: 1,
            connection: self.connection,
            session: 1,
            audience: 1,
            wire_generation: 1,
            attempt_generation: 1,
            afid: afid.0,
        })
    }
    fn read(
        &mut self,
        _: sophia_9p::authentication::Attempt,
        _: u64,
        _: u32,
        _: Instant,
    ) -> Result<sophia_9p::ReadOutcome, sophia_9p::Errno> {
        Err(sophia_9p::Errno::EACCES)
    }
    fn commit(
        &mut self,
        attempt: sophia_9p::authentication::Attempt,
        _: Instant,
    ) -> Result<(), sophia_9p::Errno> {
        if attempt.connection != self.connection {
            return Err(sophia_9p::Errno::EACCES);
        }
        self.admitted = true;
        Ok(())
    }
    fn check(
        &mut self,
        connection: sophia_9p::ConnectionId,
        _: Instant,
    ) -> Result<(), sophia_9p::Errno> {
        if self.admitted
            && connection == self.connection
            && self.live.load(Ordering::SeqCst)
            && self
                .checks_left
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |remaining| {
                    remaining.checked_sub(1)
                })
                .is_ok()
        {
            Ok(())
        } else {
            Err(sophia_9p::Errno::EACCES)
        }
    }
    fn release(&mut self, _: sophia_9p::authentication::Attempt, _: Instant) {}
    fn reset(&mut self, _: Instant) -> Result<(), sophia_9p::Errno> {
        self.admitted = false;
        Ok(())
    }
    fn close(&mut self, _: Instant) {
        self.admitted = false;
    }
    fn poll(&mut self, _: Instant) -> Result<(), sophia_9p::Errno> {
        Ok(())
    }
    fn drained(&self) -> bool {
        !self.admitted
    }
    fn admitted(&self) -> bool {
        self.admitted
    }
    fn wait(&self, _: Instant) -> Duration {
        Duration::MAX
    }
    fn admission_context(&self) -> Option<ClientAdmissionContext> {
        self.admitted.then(|| {
            ClientAdmissionContext::new(
                ClientAdmissionId::from_raw(1),
                NamespaceContext::new(
                    NamespaceId::from_raw(2),
                    NamespaceProfile::Confined,
                    NamespaceCapabilities::NONE,
                )
                .unwrap(),
                ClientAuthProvenance::new(
                    ClientAuthenticationMethod::FactotumLaunch {
                        principal: 3,
                        launch_generation: 4,
                    },
                    5,
                )
                .unwrap(),
            )
            .unwrap()
        })
    }
}

const TOPOLOGY: u64 = 41;
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 1,
    content_grant_epoch: 2,
};
const WAIT: Duration = Duration::from_secs(10);

fn test_budget(bytes: &ImageBudget) -> PanelBudget {
    PanelBudget {
        bytes: bytes.clone(),
        sources: ImageBudget::new(2),
    }
}

fn site(i: usize) -> Site {
    Site {
        scale: [1, 1],
        allocation: [11 + i as u64, 4],
        output: [21 + i as u64, 5],
        size: Size {
            width: [1920, 2560, 1920][i],
            height: 24,
        },
        target: SurfaceId::new(i as u32, 3),
    }
}
struct Fixture {
    sites: Vec<Site>,
    wire: ShellFileWire,
    live: Arc<AtomicBool>,
    #[cfg(feature = "experimental-panel-transfer")]
    checks_left: Arc<std::sync::atomic::AtomicUsize>,
    budget: ImageBudget,
    store: Option<crate::ContentResourceStore>,
    faults: Option<std::sync::mpsc::Receiver<TransferFault>>,
}
impl Fixture {
    fn new(reserve_bytes: usize) -> (Self, UnixStream) {
        Self::over(reserve_bytes, UnixStream::pair().unwrap())
    }

    fn over(reserve_bytes: usize, (local, peer): (UnixStream, UnixStream)) -> (Self, UnixStream) {
        let live = Arc::new(AtomicBool::new(true));
        let files = ShellFiles::awaiting_negotiation(
            1,
            "bar",
            false,
            JournalBounds {
                bytes: 65536,
                reserve_bytes,
            },
            100,
            Instant::now(),
        );
        let checks_left = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
        let wire = ShellFileWire::adopt(
            local,
            files,
            Some(Box::new(Factory(live.clone(), checks_left.clone()))),
            true,
        )
        .unwrap();
        (
            Self {
                sites: vec![site(0), site(1)],
                wire,
                live,
                #[cfg(feature = "experimental-panel-transfer")]
                checks_left,
                faults: None,
                store: None,
                budget: ImageBudget::new(2 * 1024 * 1024),
            },
            peer,
        )
    }
    fn select(&mut self) {
        self.select_profile(CAPABILITIES);
    }
    fn select_profile(&mut self, capabilities: u64) {
        let limits = ContentLimits::prototype(GRANT);
        let bytes = encode_limits_object(1, &limits).unwrap();
        let revision = if capabilities == 0x3004_0783 { 19 } else { 0 };
        self.wire
            .export_mut()
            .complete_negotiation_with_image_revision(Some((bytes, limits)), capabilities, revision)
            .unwrap();
    }
    fn grant(&mut self, socket: UnixStream) -> Result<(), Errno> {
        self.grant_with(socket, test_budget(&self.budget))
    }
    fn grant_with(&mut self, socket: UnixStream, budget: PanelBudget) -> Result<(), Errno> {
        let (report, faults) = std::sync::mpsc::sync_channel(1);
        let grant = Supplied {
            report,
            grant: GRANT,
            channel: 17,
            topology: TOPOLOGY,
            sites: self.sites.clone(),
            budget,
            socket: socket.into(),
            prepaid: None,
            wake: self.wire.server.wake(),
            work: None,
            store_engine: self.store.as_ref().map(|_| EngineInstance::next().unwrap()),
        };
        self.wire
            .export_mut()
            .supply_transfer(grant)
            .map_err(|e| match e {
                crate::shell_transport::files::export::transfer::SupplyError::Wire(errno) => errno,
                #[cfg(feature = "experimental-resident-transfer")]
                crate::shell_transport::files::export::transfer::SupplyError::Registration(_) => {
                    Errno::EOPNOTSUPP
                }
            })?;
        self.faults = Some(faults);
        Ok(())
    }
    fn visit(&mut self, topology: u64, now: Instant) -> Result<Option<Step>, Errno> {
        self.visit_with(topology, now, || {})
    }
    fn visit_with(
        &mut self,
        topology: u64,
        now: Instant,
        before_publish: impl FnOnce(),
    ) -> Result<Option<Step>, Errno> {
        let w = &mut self.wire;
        if let Err(e) = w.server.export_mut().check_side_channel(w.connection, now) {
            w.export_mut().revoke();
            return Err(e);
        }
        let prev = w.export().journal().size();
        let outcome = w
            .export_mut()
            .visit_transfer(topology, now, 0, self.store.as_mut());
        let outcome = if outcome == Ok(Some(Step::Complete)) {
            before_publish();
            if let Err(e) = w
                .server
                .export_mut()
                .check_side_channel(w.connection, Instant::now())
            {
                w.export_mut().revoke();
                return Err(e);
            }
            w.export_mut()
                .finish_transfer(topology, None, self.store.as_mut())
        } else {
            outcome
        };
        w.wake_if_journal_advanced(prev);
        outcome
    }
    fn attach(reserve: usize) -> (Self, Pipeline, sophia_9p_client::records::Fid) {
        Self::attach_over(reserve, UnixStream::pair().unwrap(), CAPABILITIES)
    }

    fn attach_over(
        reserve: usize,
        streams: (UnixStream, UnixStream),
        capabilities: u64,
    ) -> (Self, Pipeline, sophia_9p_client::records::Fid) {
        let (mut f, peer) = Self::over(reserve, streams);
        let end = Instant::now() + WAIT;
        let client = std::thread::spawn(move || {
            Pipeline::over(peer, PipelineLimits::default(), WAIT).unwrap()
        });
        while !client.is_finished() {
            assert!(Instant::now() < end);
            f.wire.turn().unwrap();
            std::thread::yield_now();
        }
        let mut c = client.join().unwrap();
        let (_, afid) = c.auth(b"shell", b"bar").unwrap();
        assert!(matches!(f.reply(&mut c), Reply::Auth(_)));
        let (_, root) = c.attach_with_afid(afid, b"shell", b"bar").unwrap();
        assert!(matches!(f.reply(&mut c), Reply::Attach(_)));
        f.select_profile(capabilities);
        (f, c, root)
    }
    fn reply(&mut self, c: &mut Pipeline) -> Reply {
        let end = Instant::now() + WAIT;
        loop {
            c.poll().unwrap();
            self.wire.turn().unwrap();
            c.poll().unwrap();
            if let Some((_, r)) = c.take_reply() {
                return r;
            }
            assert!(Instant::now() < end);
        }
    }
    fn active(reserve: usize) -> (Self, Pipeline, sophia_9p_client::records::Fid, UnixStream) {
        let (mut f, mut client, root) = Self::attach(reserve);
        let (file, tx) = f.open_for(&mut client, root, ImageBudget::new(2));
        (f, client, file, tx)
    }
    fn open_for(
        &mut self,
        c: &mut Pipeline,
        root: sophia_9p_client::records::Fid,
        sources: ImageBudget,
    ) -> (sophia_9p_client::records::Fid, UnixStream) {
        let (rx, tx) = UnixStream::pair().unwrap();
        self.grant_with(
            rx,
            PanelBudget {
                bytes: self.budget.clone(),
                sources,
            },
        )
        .unwrap();
        let (_, fid) = c.walk(root, &[b"pixel-transfer-v1"]).unwrap();
        assert!(matches!(self.reply(c),Reply::Walk(ref q) if q.len()==1));
        c.lopen(fid, 2).unwrap();
        assert!(matches!(self.reply(c), Reply::Lopen { .. }));
        (fid, tx)
    }
}
fn first() -> Vec<u8> {
    let mut b = b"ST1O".to_vec();
    b.extend(128u32.to_le_bytes());
    for n in [1u64, 2, 17, 1, 9, 1, 11, 4, 21, 5, TOPOLOGY] {
        b.extend(n.to_le_bytes());
    }
    for n in [1920u32, 24, 7680, 1, 0, 0, 1920, 24] {
        b.extend(n.to_le_bytes());
    }
    b
}
#[test]
fn login_alone_discloses_no_transfer_and_no_pixel_storage() {
    let _resident_slot = resident_test_slot();
    let (mut f, _) = Fixture::new(512);
    f.select();
    assert_eq!(f.grant(UnixStream::pair().unwrap().0), Err(Errno::EACCES));
    let (mut f, mut c, root) = Fixture::attach(512);
    c.walk(root, &[b"pixel-transfer-v1"]).unwrap();
    assert!(matches!(
        f.reply(&mut c),
        Reply::Error(sophia_9p_client::records::Errno::ENOENT)
    ));
    assert_eq!(f.budget.used(), 0);
    // The second allocation cannot fit. Undo the first one, too.
    f.budget = ImageBudget::new(600_000);
    assert_eq!(f.grant(UnixStream::pair().unwrap().0), Err(Errno::ENOSPC));
    assert!(!f.wire.export().disclose_transfer());
    assert_eq!(f.budget.used(), 0);
}
#[test]
fn no_reservation_means_no_request_or_partial_journal() {
    let _resident_slot = resident_test_slot();
    for reserve in [95, 183, 279] {
        let (mut f, mut c, fid, _tx) = Fixture::active(reserve);
        for _ in 0..2 {
            c.write(fid, 0, &first()).unwrap();
            assert!(matches!(
                f.reply(&mut c),
                Reply::Error(sophia_9p_client::records::Errno::EAGAIN)
            ));
        }
        assert_eq!(f.wire.export().journal().size(), 0);
        assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(None));
    }
}
#[test]
fn target_and_generation_must_match_before_any_bytes_are_requested() {
    let _resident_slot = resident_test_slot();
    let (mut f, mut c, fid, _tx) = Fixture::active(280);
    let mut legacy = first();
    legacy[..4].copy_from_slice(b"PT3O");
    c.write(fid, 0, &legacy).unwrap();
    assert!(matches!(
        f.reply(&mut c),
        Reply::Error(sophia_9p_client::records::Errno::EINVAL)
    ));
    for at in [8, 16, 24, 56, 64, 72, 80, 88] {
        let mut offer = first();
        offer[at] += 1;
        c.write(fid, 0, &offer).unwrap();
        assert!(matches!(
            f.reply(&mut c),
            Reply::Error(sophia_9p_client::records::Errno::ESTALE)
        ));
    }
    assert_eq!(f.wire.export().journal().size(), 0);
    c.write(fid, 0, &first()).unwrap();
    assert!(matches!(f.reply(&mut c), Reply::Write(128)));
    let mut next = first();
    next[32] = 2;
    c.write(fid, 0, &next).unwrap();
    assert!(matches!(
        f.reply(&mut c),
        Reply::Error(sophia_9p_client::records::Errno::EAGAIN)
    ));
    assert_eq!(f.wire.export().journal().size(), 96);
    assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(Some(Step::Waiting)));
}
#[test]
fn only_the_attached_root_reset_releases_the_issued_transfer() {
    let _resident_slot = resident_test_slot();
    use crate::authenticated_files::ProtectedFiles;
    use std::io::Read;

    let (mut f, mut c, fid, mut tx) = Fixture::active(280);
    c.write(fid, 0, &first()).unwrap();
    assert!(matches!(f.reply(&mut c), Reply::Write(128)));
    assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(Some(Step::Waiting)));
    let id = f.wire.connection;
    let other = sophia_9p::ConnectionId(id.0 ^ 1);
    let charged = f.budget.used();
    assert!(charged > 0);
    f.wire.export_mut().reset_authenticated_root(other);
    assert!(f.wire.export().disclose_transfer());
    assert_eq!(f.budget.used(), charged);
    let remaining = 65536 - f.wire.export().journal().size() as usize;
    assert!(!f.wire.export().journal().fits(remaining, true));

    for _ in 0..2 {
        f.wire.export_mut().reset_authenticated_root(id);
        assert!(!f.wire.export().disclose_transfer());
        assert!(f.wire.export().journal().fits(remaining, true));
        assert_eq!(f.budget.used(), 0);
    }
    // The root has already returned its budget and journal space. A
    // parallel fork can retain the socket until exec closes its copy.
    // Wait only for EOF, without another owner or transfer turn.
    tx.set_read_timeout(Some(WAIT)).unwrap();
    assert_eq!(tx.read(&mut [0; 1]).unwrap(), 0);
}

#[test]
fn interrupted_offer_never_publishes_a_partial_picture() {
    let _resident_slot = resident_test_slot();
    use std::io::Write;
    for cause in ["topology", "custody", "clunk", "timeout", "prefix", "eof"] {
        let (mut f, mut c, fid, mut tx) = Fixture::active(280);
        c.write(fid, 0, &first()).unwrap();
        assert!(matches!(f.reply(&mut c), Reply::Write(128)));
        let mut prefix = 1u64.to_le_bytes().to_vec();
        prefix.extend(184320u64.to_le_bytes());
        tx.write_all(&prefix[..4]).unwrap();
        let now = Instant::now();
        f.visit(TOPOLOGY, now).unwrap();
        assert!(f.budget.used() > 0);
        match cause {
            "topology" => assert_eq!(f.visit(TOPOLOGY + 1, now), Err(Errno::ESTALE)),
            "custody" => {
                f.live.store(false, Ordering::SeqCst);
                assert_eq!(f.visit(TOPOLOGY, now), Err(Errno::EACCES));
            }
            "clunk" => {
                c.clunk(fid).unwrap();
                assert!(matches!(f.reply(&mut c), Reply::Clunk));
            }
            _ => {
                match cause {
                    "prefix" => {
                        prefix[9] ^= 1;
                        tx.write_all(&prefix[4..]).unwrap();
                    }
                    "eof" => {
                        tx.shutdown(std::net::Shutdown::Write).unwrap();
                        drop(tx);
                    }
                    _ => {}
                }
                assert_eq!(
                    f.visit(
                        TOPOLOGY,
                        now + if cause == "timeout" {
                            WAIT
                        } else {
                            Duration::ZERO
                        }
                    ),
                    Ok(None),
                    "{cause}"
                );
                assert_eq!(f.wire.export().journal().size(), 280);
            }
        }
        assert_eq!(f.budget.used(), 0, "{cause}");
        assert!(!f.wire.export().disclose_transfer());
        assert!(
            f.wire
                .export_mut()
                .transfer_picture(0, EngineInstance::next().unwrap())
                .is_none()
        );
    }
}
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn verify(p: &crate::WindowImageRef, index: usize, frame: u64) {
    let size = site(index).size;
    assert_eq!(p.layout().size, size);
    assert_eq!(p.layout().frame, frame);
    let width = size.width as usize;
    assert_eq!(p.bytes().len(), width * 24 * 4);
    for (n, pixel) in p.bytes().as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = (n % width, n / width);
        let mark = if frame == 6 && x == 0 && y == 23 {
            6
        } else if frame >= 3 && x >= width - 16 && y >= 2 {
            3
        } else if frame >= 2 && (width - 28..width - 9).contains(&x) && (1..21).contains(&y) {
            2
        } else {
            1
        };
        assert_eq!(
            *pixel,
            [x as u8, y as u8, mark + index as u8 * 20, 255],
            "frame {frame}, site {index}, {x},{y}"
        );
    }
}

#[test]
#[ignore = "needs SOPHIA_PANEL_PEER, a separate supplied trial client"]
fn two_outputs_share_one_shell_journal_and_keep_independent_pixels() {
    let _resident_slot = resident_test_slot();
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};
    let (mut f, peer) = Fixture::new(560);
    let (rx, tx) = UnixStream::pair().unwrap();
    let mut socket = Some(rx);
    let mut child = Child(
        Command::new(std::env::var_os("SOPHIA_PANEL_PEER").unwrap())
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .stdout(Stdio::from(OwnedFd::from(tx)))
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + WAIT;
    let mut accepted = 0;
    let mut readers = [None, None];
    let engine = EngineInstance::next().unwrap();
    let mut closed = false;
    loop {
        assert!(Instant::now() < deadline, "peer timeout at {accepted}");
        if !closed {
            let prev = f.wire.export().journal().size();
            match f.wire.turn() {
                Ok(()) => {}
                Err(ShellTransportError::NotConnected) => closed = true,
                Err(e) => panic!("{e:?}"),
            }
            f.wire.wake_if_journal_advanced(prev);
            if !closed && f.wire.export().attached() {
                if let Some(rx) = socket.take() {
                    f.select();
                    f.grant(rx).unwrap();
                }
                if f.wire.export().disclose_transfer()
                    && f.visit(TOPOLOGY, Instant::now()).unwrap() == Some(Step::Complete)
                {
                    // Display one stays on frame one while its second frame
                    // is accepted. Its third offer must yield to display two.
                    let index = match accepted {
                        4 => 1,
                        5 => 0,
                        _ => accepted % 2,
                    };
                    let frame = (accepted / 2 + 1) as u64;
                    let p = f.wire.export_mut().transfer_picture(index, engine).unwrap();
                    verify(&p, index, frame);
                    // The last accepted image on each panel is never used.
                    if frame < 6 {
                        assert_eq!(
                            f.wire.export_mut().transfer_used(index ^ 1, &p),
                            Err(Errno::ESTALE)
                        );
                        if (index, frame) != (0, 2) {
                            f.wire.export_mut().transfer_used(index, &p).unwrap();
                        }
                        if (index, frame) == (1, 3) {
                            // The first monitor can now consume its waiting
                            // image and free the destination for request 5.
                            f.wire
                                .export_mut()
                                .transfer_used(0, readers[0].as_ref().unwrap())
                                .unwrap();
                        }
                        if let Some(before) = readers[index].replace(p) {
                            verify(&before, index, frame - 1);
                        }
                    }
                    accepted += 1;
                }
            }
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "{status:?} at {accepted}");
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(
        accepted, 12,
        "peer must submit both panels and their updates"
    );
    let journal = f.wire.export().journal();
    assert_eq!(journal.size(), 3360);
    assert_eq!(journal.records(), 0, "final cumulative acknowledgement");
    assert!(!f.wire.export().disclose_transfer());
    assert!(f.budget.used() > 0);
    for (i, image) in readers.into_iter().enumerate() {
        let mut held = f.wire.export_mut().take_transfer_displayed(i).unwrap();
        assert!(f.wire.export_mut().take_transfer_displayed(i).is_none());
        verify(&held.for_output(engine).unwrap(), i, 5);
        let replacement = EngineInstance::next().unwrap();
        assert!(held.handoff(replacement).is_none());
        drop(image.unwrap());
        let reader = held.handoff(replacement).unwrap();
        verify(&reader, i, 5);
        assert!(reader.damage().since.is_none());
    }
    #[cfg(feature = "experimental-resident-transfer")]
    f.budget.check_disposals();
    assert_eq!(f.budget.used(), 0);
}
#[test]
fn final_byte_does_not_survive_revocation_before_publication() {
    let _resident_slot = resident_test_slot();
    use std::io::Write;
    let (mut f, mut c, fid, mut tx) = Fixture::active(280);
    c.write(fid, 0, &first()).unwrap();
    assert!(matches!(f.reply(&mut c), Reply::Write(128)));
    let writer = std::thread::spawn(move || {
        tx.set_write_timeout(Some(WAIT)).unwrap();
        tx.write_all(&1u64.to_le_bytes()).unwrap();
        tx.write_all(&184320u64.to_le_bytes()).unwrap();
        tx.write_all(&vec![255u8; 184320]).unwrap();
    });
    let end = Instant::now() + WAIT;
    let live = f.live.clone();
    loop {
        let now = Instant::now();
        assert!(now < end);
        match f.visit_with(TOPOLOGY, now, || live.store(false, Ordering::SeqCst)) {
            Ok(Some(Step::Waiting | Step::Progress | Step::Draining)) => std::thread::yield_now(),
            Err(Errno::EACCES) => break,
            other => panic!("unexpected publication result {other:?}"),
        }
    }
    writer.join().unwrap();
    assert!(!live.load(Ordering::SeqCst));
    assert_eq!(f.wire.export().journal().size(), 96);
    assert_eq!(f.budget.used(), 0);
    assert!(f.wire.export_mut().take_transfer_displayed(0).is_none());
}
/// Leave the first reader alive across frame two and the next offer.
/// No third picture or second queued request may be allocated.
#[test]
fn a_waiting_offer_resumes_on_reader_drop_or_can_be_cancelled_locally() {
    let _resident_slot = resident_test_slot();
    use rustix::event::{Timespec, poll};
    use std::io::Write;
    for cancel in [false, true] {
        let (mut f, mut c, fid, tx) = Fixture::active(280);
        let initial = f.budget.used();
        let engine = EngineInstance::next().unwrap();
        let mut reader = None;
        for n in 1u8..=2 {
            let mut bytes = first();
            bytes[32] = n;
            bytes[48] = n;
            c.write(fid, 0, &bytes).unwrap();
            assert!(matches!(f.reply(&mut c), Reply::Write(128)));
            let mut stream = tx.try_clone().unwrap();
            let writer = std::thread::spawn(move || {
                stream.set_write_timeout(Some(WAIT)).unwrap();
                stream.write_all(&(n as u64).to_le_bytes()).unwrap();
                stream.write_all(&184320u64.to_le_bytes()).unwrap();
                stream.write_all(&vec![255u8; 184320]).unwrap();
            });
            let end = Instant::now() + WAIT;
            while f.visit(TOPOLOGY, Instant::now()).unwrap() != Some(Step::Complete) {
                assert!(Instant::now() < end);
                std::thread::yield_now();
            }
            writer.join().unwrap();
            let p = f.wire.export_mut().transfer_picture(0, engine).unwrap();
            f.wire.export_mut().transfer_used(0, &p).unwrap();
            if n == 1 {
                reader = Some(p);
            }
        }
        let mut offer = first();
        offer[32] = 3;
        for stale in [1, 2] {
            offer[48] = stale;
            c.write(fid, 0, &offer).unwrap();
            assert!(matches!(
                f.reply(&mut c),
                Reply::Error(sophia_9p_client::records::Errno::ESTALE)
            ));
        }
        offer[48] = 3;
        c.write(fid, 0, &offer).unwrap();
        assert!(matches!(f.reply(&mut c), Reply::Write(128)));
        offer[32] = 4;
        offer[48] = 4;
        c.write(fid, 0, &offer).unwrap();
        assert!(matches!(
            f.reply(&mut c),
            Reply::Error(sophia_9p_client::records::Errno::EAGAIN)
        ));
        assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(Some(Step::Waiting)));
        assert_eq!(f.wire.export().journal().size(), 560);
        assert_eq!(f.budget.used(), initial);
        f.wire.turn().unwrap();
        let ready = |f: &Fixture| {
            poll(
                &mut f.wire.server.poll_fds(),
                Some(&Timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                }),
            )
            .unwrap()
        };
        assert_eq!(ready(&f), 0);
        let late = Instant::now() + WAIT + Duration::from_secs(5);
        assert_eq!(f.visit(TOPOLOGY, late), Ok(Some(Step::Waiting)));
        assert_eq!(f.wire.export().journal().size(), 560);
        if cancel {
            assert_eq!(
                f.wire.export_mut().cancel_waiting(0, 4, None),
                Err(Errno::ESTALE)
            );
            f.wire.export_mut().cancel_waiting(0, 3, None).unwrap();
            assert_eq!(
                f.wire.export_mut().cancel_waiting(0, 3, None),
                Err(Errno::ESTALE)
            );
            assert_eq!(f.wire.export().journal().size(), 560 + 88 + 96);
            assert!(f.wire.export().disclose_transfer());
        } else {
            drop(reader);
            assert_eq!(ready(&f), 1);
            f.wire.turn().unwrap();
            assert_eq!(f.visit(TOPOLOGY, late), Ok(Some(Step::Progress)));
            assert_eq!(f.wire.export().journal().size(), 560 + 96);
            assert_eq!(
                f.visit(TOPOLOGY, late + Duration::from_millis(1999)),
                Ok(Some(Step::Waiting))
            );
            assert_eq!(f.wire.export().journal().size(), 560 + 96);
            assert_eq!(f.visit(TOPOLOGY, late + Duration::from_secs(2)), Ok(None));
            assert!(!f.wire.export().disclose_transfer());
            assert!(f.budget.used() < initial);
        }
    }
}

/// The peer counts every accepted offer as a generation. The store must do
/// the same when an offer is cancelled before its copy, or the next one fails.
#[test]
fn a_cancelled_offer_spends_its_generation_in_the_store_too() {
    let _resident_slot = resident_test_slot();
    let (mut f, mut c, root) = Fixture::attach(1024);
    f.store = Some(crate::ContentResourceStore::new(ContentLimits::prototype(GRANT)).unwrap());
    let (fid, _tx) = f.open_for(&mut c, root, ImageBudget::new(2));
    let mut offer = first();
    for n in 1u8..=3 {
        offer[32] = n;
        offer[48] = n;
        c.write(fid, 0, &offer).unwrap();
        assert!(matches!(f.reply(&mut c), Reply::Write(128)));
        let files = f.wire.export_mut();
        // The wrong owner cannot cancel, and leaves the offer in place.
        assert_eq!(
            files.cancel_waiting(0, u64::from(n), None),
            Err(Errno::ESTALE)
        );
        if n < 3 {
            files
                .cancel_waiting(0, u64::from(n), f.store.as_mut())
                .unwrap();
        }
    }
    assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(Some(Step::Progress)));
}

#[path = "panel_slow.rs"]
mod slow;

#[path = "panel_failure.rs"]
mod failure;

#[path = "panel_scene.rs"]
mod scene;

#[cfg(feature = "experimental-panel-transfer")]
#[path = "panel_owner.rs"]
mod owner;
