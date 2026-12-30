//! Test harness for the diskless Linux guest only. The separate socket
//! carries the writer once and one turn permit at a time. No pixel data,
//! authority or application protocol changes travel on this socket.
#![cfg(test)]
use super::*;
use sophia_protocol::pixel_ring::Epochs;
use sophia_runtime::{image_budget::ImageBudget, private_transfer::Writer};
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
    ARM, BIND, CANCELLING, CLOSED, COPYING, Key, READY, RESUME, REVOKE, STATUS, groups,
};

// Linux guest with 4 KiB pages. The two lane allocations persist until
// shutdown. Each grant debits the occupied unit once, plus its two images.
const QUEUE: u64 = 69_632;
const TOTAL: u64 = QUEUE + 2 * (BYTES as u64 + 4096);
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
}
impl Receipt {
    pub(in crate::namespace_launch) fn pending(&self, account: &ImageBudget) {
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        assert_eq!(account.used(), QUEUE);
    }
    pub(in crate::namespace_launch) fn finish(self, group: &str, account: &ImageBudget) {
        let (peak, memory) = groups::reaped(group);
        let Custody {
            key,
            alias,
            local,
            peer,
        } = self.custody.try_recv().unwrap();
        assert_eq!(Arc::strong_count(&alias), 1);
        let mut transcript = Vec::new();
        let mut packet = [0; 4096];
        loop {
            match self.output.recv(&mut packet) {
                Ok(n) if n > 0 && n < packet.len() => transcript.extend_from_slice(&packet[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                other => panic!("guest test output {other:?}"),
            }
            assert!(transcript.len() < 16384);
        }
        let transcript = String::from_utf8(transcript).unwrap();
        assert!(
            transcript.contains("test result: ok. 1 passed; 0 failed;"),
            "{transcript}"
        );
        self.pending(account);
        // A real final file release is independent of successful child exit.
        assert_eq!(key.control(STATUS), CLOSED);
        key.cannot_retire();
        drop(alias);
        key.retire();
        local.retired();
        self.pending(account);
        peer.retired();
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
            },
        )
    }
    pub(super) fn fund(self, mut grant: Grant, budget: &ImageBudget) -> (Receiver<Pixels>, Driver) {
        grant.queue_bytes = QUEUE;
        let key = Key(0, grant.scope.connection);
        let cursor = Rc::new(Cell::new(None));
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
            + if self.case == Case::Interrupted {
                1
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
                interrupt: self.case == Case::Interrupted,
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

pub(super) struct Driver {
    key: Key,
    cursor: Cursor,
    writer: Option<Arc<OwnedFd>>,
    socket: Arc<UnixDatagram>,
    interrupt: bool,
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
        let pause = self.interrupt && frame == 2;
        self.cursor.set(Some((frame, 0)));
        assert_eq!(
            self.key
                .issue(ARM, frame, pause.into(), RECORD as u64)
                .unwrap(),
            0
        );
        assert_eq!(rx.turn(scope, Instant::now()), Ok(Step::Waiting));
        for pos in (0..RECORD).step_by(MAX_TURN) {
            trial.check(serial).unwrap();
            assert_eq!(self.cursor.get().unwrap(), (frame, pos as u64));
            let packet = permit(
                trial.grant.channel().epochs,
                trial.window,
                serial,
                frame,
                pos as u64,
            );
            self.send(&packet);
            let want = if pause { COPYING } else { READY };
            while self.key.control(STATUS) != want {
                pump(&mut trial.live, offer.deadline);
            }
            assert!(Instant::now() < offer.deadline);
            if pause {
                assert_eq!(rx.turn(scope, Instant::now()), Ok(Step::Waiting));
                return;
            }
            let expected = if pos + MAX_TURN < RECORD {
                Step::Progress
            } else {
                Step::Complete
            };
            assert_eq!(rx.turn(scope, Instant::now()), Ok(expected));
        }
        assert_eq!(self.cursor.get().unwrap(), (frame, RECORD as u64));
        println!(
            "slot delivered epoch={} frame={frame} serial={serial} bytes={BYTES} turns={}",
            self.key.1,
            RECORD.div_ceil(MAX_TURN)
        );
    }

    pub(super) fn child_ready(&self, deadline: Instant) {
        let mut marker = [0; 4096];
        loop {
            assert!(Instant::now() < deadline, "child final read");
            match self.socket.recv(&mut marker) {
                Ok(1) if marker[0] == 0xff => break,
                Ok(n) if n > 0 && n < marker.len() => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                other => panic!("guest barrier {other:?}"),
            }
        }
    }
    pub(super) fn cancel(&self) {
        assert_eq!(self.key.control(STATUS), CANCELLING);
        self.key.cannot_retire();
        assert_eq!(self.key.control(RESUME), 0);
        self.key.wait(CLOSED);
        println!(
            "slot cancelled epoch={} delivered=0 late=discarded",
            self.key.1
        );
    }
}

pub(in crate::namespace_launch) struct Producer {
    writer: Option<OwnedFd>,
    reply_on: u64,
    interrupt: bool,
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
        let (reply_on, interrupt) = match std::env::var("SOPHIA_TEST_LOCK_REPORT").unwrap().as_str()
        {
            "superseded" => (3, false),
            "interrupted" => (4, true),
            "current" | "revoked" => (4, false),
            _ => panic!("unexpected guest case"),
        };
        Self {
            writer: None,
            reply_on,
            interrupt,
        }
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
        if serial != 1 && serial != self.reply_on {
            return;
        }
        assert_eq!(size, SIZE);
        let frame = if serial == 1 { 1u64 } else { 2 };
        let mut record = Vec::with_capacity(RECORD);
        record.extend(frame.to_le_bytes());
        record.extend((BYTES as u64).to_le_bytes());
        record.extend(picture(frame));
        let key = Key(0, epochs.connection_epoch);
        let deadline = Instant::now() + Duration::from_secs(2);
        for (turn, part) in record.chunks(MAX_TURN).enumerate() {
            let offset = (turn * MAX_TURN) as u64;
            let mut packet = [0; 64];
            let mut message = loop {
                assert!(Instant::now() < deadline);
                match sophia_linux_peer::receive_rights(io::stdout().as_fd(), &mut packet) {
                    Ok(m) => break m,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1))
                    }
                    Err(e) => panic!("permit: {e}"),
                }
            };
            assert_eq!(message.bytes, packet.len());
            assert_eq!(packet, permit(epochs, window, serial, frame, offset));
            assert_eq!(message.count, usize::from(self.writer.is_none()));
            if self.writer.is_none() {
                self.writer = Some(message.descriptors[0].take().unwrap());
            }
            let result = key.submit(self.writer.as_ref().unwrap(), frame, offset, part);
            if self.interrupt && frame == 2 {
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
