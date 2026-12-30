//! Test harness for the diskless Linux guest only. The separate socket
//! carries the writer once and one turn permit at a time. No pixel data,
//! authority or application protocol changes travel on this socket.
#![cfg(test)]
use super::*;
use sophia_protocol::pixel_ring::Epochs;
use sophia_runtime::private_transfer::Input;
use sophia_runtime::{
    WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{Failure, Writer},
};
use std::{
    cell::Cell,
    io::{IoSlice, IoSliceMut},
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixDatagram,
    },
    rc::Rc,
};
use t461_slot::{
    ARM, BIND, CANCELLING, CLOSED, COPYING, Key, READY, RESUME, REVOKE, STATS, STATUS, groups,
};

// Linux guest with 4 KiB pages. The two lane allocations persist until
// shutdown. Each grant debits the occupied unit once, plus its two images.
const QUEUE: u64 = 69_632;
const IMAGE: u64 = BYTES as u64 + 4096;
pub(in crate::namespace_launch) const TOTAL: u64 = QUEUE + 2 * IMAGE;
const RECORD: usize = 16 + BYTES;

pub(in crate::namespace_launch) struct Launch {
    pub(super) case: Case,
    pid: u32,
    socket: Arc<UnixDatagram>,
    custody: mpsc::SyncSender<Custody>,
}

struct Custody {
    key: Key,
    alias: Arc<OwnedFd>,
    local: Writer,
    peer: Writer,
}
pub(in crate::namespace_launch) struct Receipt {
    custody: mpsc::Receiver<Custody>,
    // Keep the libtest output sink open through the child's final report.
    output: Arc<UnixDatagram>,
    case: Case,
}
impl Receipt {
    pub(in crate::namespace_launch) fn pending(&self, account: &ImageBudget) {
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        assert_eq!(account.used(), QUEUE + IMAGE);
    }
    pub(in crate::namespace_launch) fn finish(
        self,
        group: &str,
        account: &ImageBudget,
        previous: WindowImageRef,
    ) {
        let (peak, memory) = groups::reaped(group);
        let Custody {
            key,
            alias,
            local,
            peer,
        } = self.custody.try_recv().unwrap();
        assert_eq!(Arc::strong_count(&alias), 1);
        let mut markers = 0;
        let mut transcript = Vec::new();
        let mut packet = [0; 4096];
        loop {
            match self.output.recv(&mut packet) {
                Ok(1) if packet[0] == 0xff => markers += 1,
                Ok(n) if n > 0 && n < packet.len() => transcript.extend_from_slice(&packet[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                other => panic!("guest test output {other:?}"),
            }
            assert!(transcript.len() < 16384);
        }
        assert_eq!(markers, usize::from(self.case == Case::Interrupted));
        let transcript = String::from_utf8(transcript).unwrap();
        assert!(
            transcript.contains("test result: ok. 1 passed; 0 failed;"),
            "{transcript}"
        );
        if self.case == Case::Silent {
            println!("slot suffix epoch={} after=closed result=cancelled", key.1);
        }
        self.pending(account);
        // A real final file release is independent of successful child exit.
        assert_eq!(key.control(STATUS), CLOSED);
        key.cannot_retire();
        quiet(self.case);
        let holds = usize::from(self.case == Case::Interrupted);
        let ready = if matches!(self.case, Case::Silent | Case::Interrupted) {
            RECORD.div_ceil(MAX_TURN) + 1
        } else {
            2 * RECORD.div_ceil(MAX_TURN)
        };
        assert_eq!(key.control(STATS), ready * 0x101 + holds * 0x1010000);
        println!(
            "slot service epoch={} ready={ready} observed={ready} held={holds} idle=quiet",
            key.1
        );
        drop(alias);
        key.retire();
        local.retired();
        self.pending(account);
        peer.retired();
        assert_eq!(account.used(), IMAGE);
        assert_eq!(previous.id().frame, 1);
        assert_eq!(previous.bytes(), picture(1));
        println!(
            "slot reader epoch={} retired=1 frame=1 charge={IMAGE}",
            key.1
        );
        drop(previous);
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        assert_eq!(account.used(), 0);
        println!(
            "slot receipt epoch={} peak={peak} memory={memory} empty=1 alias=blocked retired=1 final=0",
            key.1
        );
    }
}

impl Launch {
    pub(in crate::namespace_launch) fn new(
        case: Case,
        pid: u32,
        socket: UnixDatagram,
    ) -> (Self, Receipt) {
        socket.set_nonblocking(true).unwrap();
        let socket = Arc::new(socket);
        let (custody, rx) = mpsc::sync_channel(1);
        (
            Self {
                case,
                pid,
                socket: socket.clone(),
                custody,
            },
            Receipt {
                custody: rx,
                output: socket,
                case,
            },
        )
    }
    pub(super) fn fund(self, mut grant: Grant, budget: &ImageBudget) -> (Receiver<Pixels>, Driver) {
        grant.queue_bytes = QUEUE;
        let key = Key(
            u64::from(self.case == Case::Neighbour),
            grant.scope.connection,
        );
        let cursor = Rc::new(Cell::new(None));
        if self.case == Case::Current {
            // Same grant and hierarchy. Neither negative may create a writer.
            let short = budget.within(TOTAL - 1);
            assert!(matches!(
                Receiver::resident_window(Pixels(key, cursor.clone()), grant, &short, || {}),
                Err(Failure::Budget)
            ));
            assert_eq!(short.used(), 0);
            assert!(matches!(
                Receiver::supplied(
                    Pixels(key, cursor.clone()),
                    grant,
                    budget,
                    |b| b.len() - 1,
                    || {}
                ),
                Err(Failure::Unbacked)
            ));
            assert_eq!(budget.used(), 0);
            println!("slot controls short=refused supplied_backing=incomplete charged=0");
        }
        let mut rx =
            Receiver::resident_window(Pixels(key, cursor.clone()), grant, budget, || {}).unwrap();
        assert_eq!(budget.used(), TOTAL);
        let local = rx.before_writer_handoff(2).unwrap();
        let peer = local.before_copy().unwrap();
        assert!(peer.before_copy().is_none());
        let fd = Arc::new(key.create());
        cursor.set(Some((0, 0)));
        let turns = RECORD.div_ceil(MAX_TURN) as u64;
        let claims = turns
            + if matches!(self.case, Case::Interrupted | Case::Silent) {
                2
            } else {
                turns
            };
        assert_eq!(
            key.issue(BIND, 123, 0, self.pid.into())
                .unwrap_err()
                .raw_os_error(),
            Some(22)
        );
        assert_eq!(key.issue(BIND, claims, 0, self.pid.into()).unwrap(), 0);
        key.reject_other_owner(&fd);
        // Keep the original file in the owner's custody through reap.
        let pass = fd.clone();
        self.custody
            .send(Custody {
                key,
                alias: fd,
                local,
                peer,
            })
            .unwrap();
        println!(
            "slot funded epoch={} pid={} resident={TOTAL} queue={QUEUE} other=refused claims={claims}",
            key.1, self.pid
        );
        (
            rx,
            Driver {
                key,
                cursor,
                writer: Some(pass),
                socket: self.socket,
                case: self.case,
                quiet_visits: 0,
                deadline: Instant::now(),
            },
        )
    }
}

type Cursor = Rc<Cell<Option<(u64, u64)>>>;
pub(super) struct Pixels(Key, Cursor);
impl Input for Pixels {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        let (frame, offset) = self.1.get().unwrap();
        let n = self.0.take(frame, offset, to)?;
        self.1.set(Some((frame, offset + n as u64)));
        Ok(n)
    }
}
impl Drop for Pixels {
    fn drop(&mut self) {
        if self.1.take().is_some() {
            assert_eq!(self.0.control(REVOKE), 0);
        }
    }
}

pub(super) fn interests(case: Case) -> rustix::event::PollFlags {
    use rustix::event::PollFlags;
    if case == Case::Neighbour {
        // The paused writer on lane zero is the sole PRI source. Its
        // owner has already witnessed the pause and parked the connection.
        PollFlags::IN
    } else {
        PollFlags::IN | PollFlags::PRI
    }
}

fn quiet(case: Case) {
    use rustix::event::{PollFd, Timespec, poll};
    let device = io::stdin();
    let mut fds = [PollFd::new(&device, interests(case))];
    assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
}

pub(super) enum Turn {
    Pending,
    Held(Key),
    Expired,
    Complete,
}

pub(super) struct Driver {
    deadline: Instant,
    key: Key,
    cursor: Cursor,
    writer: Option<Arc<OwnedFd>>,
    socket: Arc<UnixDatagram>,
    case: Case,
    quiet_visits: usize,
}

// Compare what this application read against the owner's checked scope.
// These bytes are fixture assertions, never an admission credential.
fn permit(epochs: Epochs, window: WindowName, serial: u64, frame: u64, offset: u64) -> [u8; 64] {
    let mut bytes = [0; 64];
    bytes[..16].copy_from_slice(window.as_bytes());
    for (dst, word) in bytes[16..].chunks_exact_mut(8).zip([
        epochs.connection_epoch,
        epochs.content_grant_epoch,
        epochs.channel_generation,
        serial,
        frame,
        offset,
    ]) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

impl Driver {
    fn send(&mut self, packet: &[u8]) {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let writer = self.writer.take();
        let rights;
        if let Some(fd) = &writer {
            rights = [fd.as_fd()];
            assert!(control.push(SendAncillaryMessage::ScmRights(&rights)));
        }
        assert_eq!(
            sendmsg(
                &*self.socket,
                &[IoSlice::new(packet)],
                &mut control,
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL
            ),
            Ok(packet.len())
        );
    }

    pub(super) fn receive(
        &mut self,
        trial: &mut Trial,
        rx: &mut Receiver<Pixels>,
        scope: Scope,
        offer: Offer,
        serial: u64,
    ) {
        let frame = offer.layout.frame;
        let pause = self.case == Case::Interrupted && frame == 2;
        self.cursor.set(Some((frame, 0)));
        assert_eq!(
            self.key
                .issue(ARM, frame, pause.into(), RECORD as u64)
                .unwrap(),
            0
        );
        assert_eq!(rx.turn(scope, Instant::now()), Ok(Step::Waiting));
        self.deadline = offer.deadline;
        self.next(trial, serial);
    }

    fn next(&mut self, trial: &mut Trial, serial: u64) {
        trial.check(serial).unwrap();
        let (frame, offset) = self.cursor.get().unwrap();
        quiet(self.case);
        self.send(&permit(
            trial.grant.channel().epochs,
            trial.window,
            serial,
            frame,
            offset,
        ));
    }

    // Never take a chunk on the strength of a timer or a 9P wake. The
    // device records the first matching poll on every transition.
    pub(super) fn advance(
        &mut self,
        trial: &mut Trial,
        rx: &mut Receiver<Pixels>,
        scope: Scope,
        serial: u64,
    ) -> Turn {
        let (frame, offset) = self.cursor.get().unwrap();
        let now = Instant::now();
        if self.case == Case::Silent && frame == 2 && offset == MAX_TURN as u64 {
            self.quiet_visits += 1;
            assert!(self.quiet_visits <= 256, "worker spun");
            if now < self.deadline {
                return Turn::Pending;
            }
            trial.check(serial).unwrap();
            assert_eq!(self.key.control(STATUS), t461_slot::EMPTY);
            assert_eq!(rx.turn(scope, now), Err(Failure::Deadline));
            assert_eq!(self.key.control(STATUS), CLOSED);
            let late = Instant::now().duration_since(self.deadline);
            assert!(late < Duration::from_millis(500));
            println!(
                "slot timeout epoch={} deadline_ms=2000 late_us={} visits={} published=0",
                self.key.1,
                late.as_micros(),
                self.quiet_visits
            );
            // Only now may the silent child try the withheld suffix.
            self.send(&[0xfe]);
            return Turn::Expired;
        }
        assert!(now < self.deadline, "slot deadline");
        let stats = self.key.control(STATS);
        if self.case == Case::Interrupted && frame == 2 && offset == MAX_TURN as u64 {
            if stats >> 24 == 0 {
                return Turn::Pending;
            }
            assert_eq!(self.key.control(STATUS), COPYING);
            assert_eq!(rx.turn(scope, now), Ok(Step::Waiting));
            return Turn::Held(self.key);
        }
        let observed = (stats >> 8) & 255;
        let consumed =
            (frame as usize - 1) * RECORD.div_ceil(MAX_TURN) + offset as usize / MAX_TURN;
        if observed == consumed {
            return Turn::Pending;
        }
        assert_eq!(observed, consumed + 1);
        assert_eq!(self.key.control(STATUS), READY);
        trial.check(serial).unwrap();
        let result = rx.turn(scope, Instant::now()).unwrap();
        if offset as usize + MAX_TURN < RECORD {
            assert_eq!(result, Step::Progress);
            assert_eq!(
                self.cursor.get().unwrap(),
                (frame, offset + MAX_TURN as u64)
            );
            if frame == 2 && offset == 0 && matches!(self.case, Case::Silent | Case::Interrupted) {
                println!(
                    "slot prefix epoch={} frame=2 bytes={MAX_TURN} published=0",
                    self.key.1
                );
            }
            self.next(trial, serial);
            return Turn::Pending;
        }
        assert_eq!(result, Step::Complete);
        assert_eq!(self.cursor.get().unwrap(), (frame, RECORD as u64));
        quiet(self.case);
        println!(
            "slot delivered epoch={} frame={frame} serial={serial} bytes={BYTES} turns={}",
            self.key.1,
            RECORD.div_ceil(MAX_TURN)
        );
        Turn::Complete
    }

    pub(super) fn marker(&self) -> &UnixDatagram {
        &self.socket
    }

    pub(super) fn child_ready(&self) -> bool {
        let mut marker = [0; 4096];
        match self.socket.recv(&mut marker) {
            Ok(1) if marker[0] == 0xff => true,
            Ok(n) if n > 0 && n < marker.len() => false,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
            other => panic!("guest barrier {other:?}"),
        }
    }

    pub(super) fn cancel(&self) {
        assert!(Instant::now() < self.deadline, "interruption after expiry");
        assert_eq!(self.key.control(STATUS), CANCELLING);
        self.key.cannot_retire();
        assert_eq!(self.key.control(RESUME), 0);
        // The supervisor verifies CLOSED after reap. The worker never waits.
        println!(
            "slot cancelled epoch={} published=0 late=discarded",
            self.key.1
        );
    }
}

fn receive_permit(packet: &mut [u8], deadline: Instant) -> sophia_linux_peer::ReceivedRights {
    loop {
        assert!(Instant::now() < deadline);
        match sophia_linux_peer::receive_rights(io::stdout().as_fd(), packet) {
            Ok(m) => return m,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                use rustix::event::{PollFd, PollFlags, Timespec, poll};
                let fd = io::stdout();
                let mut fds = [PollFd::new(&fd, PollFlags::IN)];
                let timeout =
                    Timespec::try_from(deadline.saturating_duration_since(Instant::now())).unwrap();
                assert_eq!(poll(&mut fds, Some(&timeout)).unwrap(), 1);
            }
            Err(e) => panic!("permit: {e}"),
        }
    }
}

pub(in crate::namespace_launch) struct Producer {
    writer: Option<OwnedFd>,
    case: Case,
}
impl Producer {
    pub(in crate::namespace_launch) fn new() -> Self {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let limit = Rlimit {
            current: Some(1024 * 1024),
            maximum: Some(1024 * 1024),
        };
        setrlimit(Resource::Memlock, limit).unwrap();
        assert_eq!(getrlimit(Resource::Memlock).maximum, Some(1024 * 1024));
        assert_eq!(getrlimit(Resource::Nofile).maximum, Some(256));
        let case = match std::env::var("SOPHIA_TEST_LOCK_REPORT").unwrap().as_str() {
            "superseded" => Case::Superseded,
            "interrupted" => Case::Interrupted,
            "silent" => Case::Silent,
            "neighbour" => Case::Neighbour,
            "current" => Case::Current,
            "revoked" => Case::Revoked,
            _ => panic!("unexpected guest case"),
        };
        Self { writer: None, case }
    }
    pub(in crate::namespace_launch) fn ready(self) {
        // This marker orders the fixture. Only the driver's release
        // and the protected launch receipt permit an accounting refund.
        drop(self.writer.expect("received writer"));
        assert_eq!(
            rustix::net::send(io::stdout(), &[0xff], rustix::net::SendFlags::NOSIGNAL),
            Ok(1)
        );
    }
    pub(in crate::namespace_launch) fn draw(
        &mut self,
        epochs: Epochs,
        window: WindowName,
        configured: (u64, (u32, u32)),
    ) {
        let (serial, size) = configured;
        let reply_on = if self.case == Case::Superseded { 3 } else { 4 };
        if serial != 1 && serial != reply_on {
            return;
        }
        assert_eq!(size, SIZE);
        let frame = if serial == 1 { 1u64 } else { 2 };
        let mut record = Vec::with_capacity(RECORD);
        record.extend(frame.to_le_bytes());
        record.extend((BYTES as u64).to_le_bytes());
        record.extend(picture(frame));
        let key = Key(
            u64::from(self.case == Case::Neighbour),
            epochs.connection_epoch,
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        for (turn, part) in record.chunks(MAX_TURN).enumerate() {
            let offset = (turn * MAX_TURN) as u64;
            let mut packet = [0; 64];
            let mut message = receive_permit(&mut packet, deadline);
            assert_eq!(message.bytes, packet.len());
            assert_eq!(packet, permit(epochs, window, serial, frame, offset));
            assert_eq!(message.count, usize::from(self.writer.is_none()));
            if self.writer.is_none() {
                self.writer = Some(message.descriptors[0].take().unwrap());
            }
            if self.case == Case::Silent && frame == 2 && offset == MAX_TURN as u64 {
                // Keep the actual writer through expiry. This wait belongs
                // to the child and does not change the receiver deadline.
                let reply = receive_permit(&mut packet, Instant::now() + Duration::from_secs(4));
                assert_eq!((reply.bytes, reply.count, packet[0]), (1, 0, 0xfe));
            }
            let result = key.submit(self.writer.as_ref().unwrap(), frame, offset, part);
            if matches!(self.case, Case::Interrupted | Case::Silent)
                && frame == 2
                && offset == MAX_TURN as u64
            {
                assert_eq!(result.unwrap_err().raw_os_error(), Some(125));
                return;
            }
            result.unwrap();
            if frame == 1 && turn == 0 {
                // Even a sibling thread with the very same process and file
                // cannot claim a chunk after the first caller is bound.
                std::thread::scope(|scope| {
                    let writer = self.writer.as_ref().unwrap();
                    let error = scope
                        .spawn(move || key.submit(writer, frame, offset, part))
                        .join()
                        .unwrap()
                        .unwrap_err();
                    assert_eq!(error.raw_os_error(), Some(1));
                });
            }
        }
        if frame == 2 {
            let extra = key.submit(self.writer.as_ref().unwrap(), frame, 0, &record[..MAX_TURN]);
            assert_eq!(extra.unwrap_err().raw_os_error(), Some(122));
        }
    }
}
