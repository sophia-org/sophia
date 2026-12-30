//! Guest driver for the same 9P records as a shell. Only the launch
//! descriptor goes over the authenticated image socket. The datagram
//! attached to stdout carries the child test transcript only.
use super::*;
use rustix::event::{PollFd, PollFlags};
use sophia_protocol::{
    ContentGrant, ContentReason,
    pixel_ring::window_target,
    shell_files::{ShellFileHeader, ShellFileKind, encode_shell_file_resource_status},
};
pub(super) use sophia_runtime::private_transfer::Pull as Pixels;
use sophia_runtime::private_transfer::{Writer, wire};
use sophia_runtime::{
    WindowImageRef,
    image_budget::ImageBudget,
    private_transfer::{Failure, PullExit},
};
use std::{fs::File, os::unix::net::UnixDatagram};
use t461_slot::groups;

const QUEUE: u64 = (BYTES as u64).next_multiple_of(4096) + 4096;
const IMAGE: u64 = BYTES as u64 + 4096;
pub(in crate::namespace_launch) const TOTAL: u64 = QUEUE + 2 * IMAGE;
pub(in crate::namespace_launch) struct Launch {
    pub(super) case: Case,
    pid: u32,
    custody: mpsc::SyncSender<Custody>,
}

struct Custody {
    epoch: u64,
    exit: PullExit,
    writer: Writer,
}
pub(in crate::namespace_launch) struct Receipt {
    custody: mpsc::Receiver<Custody>,
    // Keep the libtest output sink open through the child's final report.
    output: UnixDatagram,
}
impl Receipt {
    pub(in crate::namespace_launch) fn pending(&self, account: &ImageBudget) {
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        assert!((IMAGE..=TOTAL).contains(&account.used()));
    }
    pub(in crate::namespace_launch) fn finish(
        self,
        group: &str,
        account: &ImageBudget,
        previous: WindowImageRef,
    ) {
        let (peak, memory) = groups::reaped(group);
        let Custody {
            epoch,
            exit,
            writer,
        } = self.custody.try_recv().unwrap();
        // The guest grants exactly one handoff. A missing reap receipt
        // leaves the source charged even if the helper has already exited.
        assert!(account.used() >= IMAGE + QUEUE);
        writer.retired();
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
        let deadline = Instant::now() + Duration::from_secs(2);
        while !exit.reaped() || account.used() != IMAGE {
            self.pending(account);
            assert!(Instant::now() < deadline, "helper reap or account release");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(account.used(), IMAGE);
        assert_eq!(previous.id().frame, 1);
        assert_eq!(previous.bytes(), picture(1));
        println!("pull reader epoch={epoch} reaped=1 frame=1 charge={IMAGE}");
        drop(previous);
        account.check_disposals();
        assert_eq!(account.take_disposal_fault(), None);
        assert_eq!(account.used(), 0);
        println!("pull receipt epoch={epoch} peak={peak} memory={memory} empty=1 final=0");
    }
}

impl Launch {
    pub(in crate::namespace_launch) fn new(
        case: Case,
        pid: u32,
        socket: UnixDatagram,
    ) -> (Self, Receipt) {
        socket.set_nonblocking(true).unwrap();
        let (custody, rx) = mpsc::sync_channel(1);
        (
            Self { case, pid, custody },
            Receipt {
                custody: rx,
                output: socket,
            },
        )
    }
    pub(super) fn fund(self, mut grant: Grant, budget: &ImageBudget) -> (Receiver<Pixels>, Driver) {
        grant.queue_bytes = QUEUE;
        let epoch = grant.scope.connection;
        let (mut rx, source, exit) = Receiver::<Pixels>::pull(grant, budget, || {}).unwrap();
        assert_eq!(budget.used(), TOTAL);
        let pid = exit.pid();
        groups::member("/cg/lab/owner", pid);
        assert_ne!(self.pid, pid);
        let writer = rx.before_writer_handoff(1).unwrap();
        assert!(writer.before_copy().is_none());
        self.custody
            .send(Custody {
                epoch,
                exit,
                writer,
            })
            .unwrap();
        println!(
            "pull funded epoch={epoch} pid={} helper={pid} resident={TOTAL} queue={QUEUE}",
            self.pid
        );
        (
            rx,
            Driver {
                key: Key(pid, epoch),
                writer: Some(source),
                case: self.case,
                state: State::Ready,
                outstanding: None,
                seq: 0,
                deadline: Instant::now(),
                visits: 0,
            },
        )
    }
}

#[derive(Clone, Copy)]
pub(in crate::namespace_launch) struct Key(u32, pub(super) u64);
impl Key {
    fn stopped(self) -> bool {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.0)).unwrap();
        assert!(
            status
                .lines()
                .any(|l| l == format!("PPid:\t{}", std::process::id()))
        );
        status.lines().any(|l| l.starts_with("State:\tT "))
    }
    pub(in crate::namespace_launch) fn check_held(self) {
        assert!(self.stopped());
    }
}

enum State {
    Producer,
    Stopping,
    Inflight,
    Ready,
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
    state: State,
    writer: Option<File>,
    outstanding: Option<wire::Loan>,
    seq: u64,
    case: Case,
    visits: usize,
}
fn sites(scope: Scope, window: WindowName) -> ([u64; 2], [u64; 2]) {
    (
        [window_target(window.as_bytes()).unwrap(), 1],
        [scope.channel, scope.grant],
    )
}

fn discovery(scope: Scope, window: WindowName) -> [u8; 88] {
    let (allocation, route) = sites(scope, window);
    let size = Size {
        width: SIZE.0 as i32,
        height: SIZE.1 as i32,
    };
    wire::discovery(
        true,
        [scope.connection, scope.grant, scope.channel],
        1,
        std::iter::once((allocation, route, size)),
    )
    .try_into()
    .unwrap()
}

impl Driver {
    pub(super) fn receive(&mut self, trial: &mut Trial, scope: Scope, serial: u64) {
        trial.check(serial).unwrap();
        assert!(matches!(self.state, State::Ready));
        assert!(self.outstanding.is_none());
        assert_eq!(scope.connection, self.key.1);
        if serial == 1 {
            let (files, id) = trial.live.windows.files();
            files
                .files_mut()
                .enable_pull(
                    id,
                    trial.window,
                    trial.grant,
                    discovery(scope, trial.window),
                )
                .unwrap();
        }
        self.state = State::Producer;
    }

    fn issue(
        &mut self,
        trial: &mut Trial,
        rx: &mut Receiver<Pixels>,
        scope: Scope,
        serial: u64,
    ) -> bool {
        if let Some(source) = &self.writer {
            let images = trial.live.images.as_ref().unwrap().0.trial_images();
            match images.send_pull_source(source, &discovery(scope, trial.window)) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return false,
                result => result.unwrap(),
            }
            drop(self.writer.take());
        }
        let (files, id) = trial.live.windows.files();
        let Some(packet) = files
            .files_mut()
            .take_pull_offer(id, trial.window, trial.grant)
            .unwrap()
        else {
            return false;
        };
        let msg = wire::Submission::decode(
            &packet,
            true,
            [scope.connection, scope.grant, scope.channel],
            serial,
        )
        .unwrap();
        assert_eq!((msg.allocation, msg.output), sites(scope, trial.window));
        let frame = self.seq / 3 + 1;
        assert_eq!(
            (
                msg.loan.number,
                msg.loan.resource.id,
                msg.loan.resource.generation
            ),
            (frame, 1, frame)
        );
        let layout = msg
            .layout(
                frame,
                Size {
                    width: SIZE.0 as i32,
                    height: SIZE.1 as i32,
                },
            )
            .unwrap();
        let now = Instant::now();
        self.deadline =
            now + Duration::from_millis(trial.grant.channel().validation_timeout_ms.into());
        let request = rx
            .begin(
                scope,
                Offer {
                    layout,
                    damage: msg.damage,
                    deadline: self.deadline,
                },
                now,
            )
            .unwrap();
        assert_eq!(request.bytes, BYTES);
        self.seq += 1;
        let q = msg.loan.event(true, scope, self.seq, Ok(request));
        files
            .files_mut()
            .queue_pull(id, trial.window, trial.grant, &q)
            .unwrap();
        trial.live.windows.wake().wake();
        self.outstanding = Some(msg.loan);
        true
    }

    pub(super) fn settle(&mut self, trial: &mut Trial, scope: Scope, reason: ContentReason) {
        let loan = self.outstanding.take().unwrap();
        let grant = ContentGrant {
            connection_epoch: scope.connection,
            content_grant_epoch: scope.grant,
        };
        let record = loan.status(grant, reason, BYTES as u64);
        self.seq += 1;
        let status = encode_shell_file_resource_status(
            ShellFileHeader {
                kind: ShellFileKind::ResourceStatus,
                connection_epoch: scope.connection,
                submission_id: 0,
                sequence: self.seq,
            },
            &record,
        )
        .unwrap();
        self.seq += 1;
        let release = loan.event(true, scope, self.seq, Err(reason));
        let (files, id) = trial.live.windows.files();
        files
            .files_mut()
            .queue_pull(id, trial.window, trial.grant, &status)
            .unwrap();
        files
            .files_mut()
            .release_pull(id, trial.window, trial.grant, release.try_into().unwrap())
            .unwrap();
        trial.live.windows.wake().wake();
        println!(
            "pull settled epoch={} frame={} sequence={} reason={reason:?}",
            scope.connection, loan.number, self.seq
        );
    }

    pub(super) fn drained(trial: &mut Trial) -> bool {
        let (files, id) = trial.live.windows.files();
        files
            .files()
            .pull_drained(id, trial.window, trial.grant)
            .unwrap()
    }

    pub(super) fn interest<'a>(&'a self, rx: &'a Receiver<Pixels>) -> Option<PollFd<'a>> {
        match self.state {
            State::Producer => None,
            State::Inflight => Some(PollFd::from_borrowed_fd(rx.pull_fd(), PollFlags::IN)),
            State::Stopping => None,
            State::Ready => unreachable!(),
        }
    }
    pub(super) fn advance(
        &mut self,
        trial: &mut Trial,
        rx: &mut Receiver<Pixels>,
        scope: Scope,
        serial: u64,
    ) -> Turn {
        let frame = if serial == 1 { 1 } else { 2 };
        let hold = frame == 2 && matches!(self.case, Case::Interrupted | Case::Silent);
        trial.check(serial).unwrap();
        if matches!(self.state, State::Producer) {
            if !self.issue(trial, rx, scope, serial) {
                return Turn::Pending;
            }
            if hold {
                use rustix::process::{Signal, pidfd_send_signal};
                let fd = sophia_linux_peer::child_exit_handle(self.key.0).unwrap();
                pidfd_send_signal(fd, Signal::STOP).unwrap();
                self.state = State::Stopping;
            }
        }
        if !matches!(self.state, State::Inflight) {
            assert!(Instant::now() < self.deadline);
            if hold && (!self.key.stopped() || !Self::drained(trial)) {
                return Turn::Pending;
            }
            rx.dispatch_pull(scope).unwrap();
            self.state = State::Inflight;
            assert_eq!(
                rx.pull_counts(),
                (
                    frame,
                    frame - 1,
                    (frame - 1) * BYTES as u64,
                    (frame - 1) * 4
                )
            );
            if hold {
                println!(
                    "pull stopped epoch={} frame=2 dispatched=1 published=0",
                    self.key.1
                );
                if self.case == Case::Interrupted {
                    assert_eq!(rx.turn(scope, Instant::now()), Ok(Step::Waiting));
                    return Turn::Held(self.key);
                }
            }
        }
        let now = Instant::now();
        if hold {
            self.visits += 1;
            assert!(self.visits <= 256);
            self.key.check_held();
            if now >= self.deadline {
                assert_eq!(rx.turn(scope, now), Err(Failure::Deadline));
                let late = now - self.deadline;
                assert!(late < Duration::from_millis(500));
                println!(
                    "pull timeout epoch={} deadline_ms=2000 late_us={} visits={} published=0",
                    self.key.1,
                    late.as_micros(),
                    self.visits
                );
                return Turn::Expired;
            }
        }
        match rx.turn(scope, now).unwrap() {
            Step::Waiting => Turn::Pending,
            Step::Complete => {
                assert!(!hold);
                assert_eq!(
                    rx.pull_counts(),
                    (frame, frame, frame * BYTES as u64, frame * 4)
                );
                self.state = State::Ready;
                println!(
                    "pull delivered epoch={} frame={frame} serial={serial} bytes={BYTES}",
                    self.key.1
                );
                Turn::Complete
            }
            other => panic!("unexpected pull step {other:?}"),
        }
    }
    pub(super) fn cancel(&self) {
        assert!(Instant::now() < self.deadline, "interruption after expiry");
        assert!(matches!(self.state, State::Inflight));
        println!("pull cancelled epoch={} published=0", self.key.1);
    }
}
