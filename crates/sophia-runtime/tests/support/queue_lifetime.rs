//! Private Linux lab. The test binary and its single-task children
//! run alone in a disposable IPC namespace. See tools/probes/t461.
use super::*;
use sophia_linux_peer::{
    ResidentPixels,
    queue_test::{self, CHUNK, Reader},
};
use sophia_protocol::{Size, pixel_ring::RingRefusedReason};
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

// The fixture reserves a queue allowance, not a measured kernel ceiling.
const QUEUE: u64 = 64 * 1024;
const WIDTH: i32 = 1920;
const HEIGHT: i32 = 24;
const BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
const TIMEOUT: Duration = Duration::from_secs(2);

struct Messages(Reader);

impl Input for Messages {
    fn try_receive(&mut self, to: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        // mq_receive requires a full message buffer even on the last turn.
        let mut scratch = [0; CHUNK];
        let n = self.0.receive(&mut scratch)?;
        let room: usize = to.iter().map(|span| span.len()).sum();
        if n > room {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut rest = &scratch[..n];
        for span in to {
            let take = span.len().min(rest.len());
            span[..take].copy_from_slice(&rest[..take]);
            rest = &rest[take..];
        }
        Ok(n)
    }
}

fn until(mut done: impl FnMut() -> bool) {
    let stop = Instant::now() + TIMEOUT;
    while !done() {
        assert!(Instant::now() < stop, "test barrier timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

// Every confined child has one writer and one command pipe. Its parent
// tracks the exact child even when two writers share a single queue.
struct Lane {
    receiver: Option<Receiver<Messages>>,
    writer: Child,
    debit: Option<Writer>,
    scope: Scope,
}

impl Lane {
    fn start(account: &ImageBudget, target: Target, channel: u64) -> Self {
        Self::launch(account, target, channel, false).0
    }

    fn launch(
        account: &ImageBudget,
        target: Target,
        channel: u64,
        duplicate: bool,
    ) -> (Self, Option<Self>) {
        let scope = Scope {
            connection: channel,
            grant: channel,
            channel,
            target,
        };
        let grant = Grant {
            scope,
            max_width: WIDTH,
            max_height: HEIGHT,
            capacity: BYTES,
            queue_bytes: QUEUE,
        };
        let debit = QueueCharge::local(account.reserve(QUEUE).unwrap());
        let [funds] = Funding::resident([grant], account, Some(&debit)).unwrap();
        let (reader, writer) = queue_test::pair().unwrap();
        let mut rx = Receiver::resident_on(Messages(reader), funds, || {}).unwrap();
        match target {
            Target::Component(_) => Receiver::pin_panel(std::iter::once(&mut rx)),
            Target::Window(_) => Receiver::pin_destinations(std::iter::once(&mut rx), |t| {
                matches!(t, Target::Window(_))
            }),
        }
        .unwrap();
        let first = rx
            .before_writer_handoff(if duplicate { 2 } else { 1 })
            .unwrap();
        let reader = &rx.input.as_ref().unwrap().0;
        let other = duplicate.then(|| {
            let copy = first.before_copy().unwrap();
            Self::spawn(scope, reader, writer.try_clone().unwrap(), copy)
        });
        assert!(first.before_copy().is_none());
        let mut lane = Self::spawn(scope, reader, writer, first);
        lane.receiver = Some(rx);
        (lane, other)
    }

    fn spawn(scope: Scope, reader: &Reader, writer: std::os::fd::OwnedFd, debit: Writer) -> Self {
        let writer = Command::new("/sender")
            .stdin(Stdio::piped())
            .stdout(Stdio::from(writer))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let lane = Self {
            receiver: None,
            writer,
            scope,
            debit: Some(debit),
        };
        // The trusted bootstrap sends its single test marker only after
        // installing the filter and checking negative controls.
        let mut buf = [0; CHUNK];
        until(|| match reader.receive(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => false,
            Ok(1) if buf[0] == b'R' => true,
            result => panic!("sender startup: {result:?}"),
        });
        let proc = std::path::Path::new("/proc").join(lane.writer.id().to_string());
        let status = std::fs::read_to_string(proc.join("status")).unwrap();
        for (key, expected) in [("Threads", "1"), ("NoNewPrivs", "1"), ("Seccomp", "2")] {
            let value = status
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(field, _)| *field == key)
                .unwrap()
                .1
                .trim();
            assert_eq!(value, expected, "{key}");
        }
        let fds = std::fs::read_dir(proc.join("fd"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(fds, ["0".into(), "1".into()].into());
        lane
    }

    fn reader(&self) -> &Reader {
        &self.receiver.as_ref().unwrap().input.as_ref().unwrap().0
    }

    fn signal(&mut self, command: u8) {
        self.writer
            .stdin
            .as_mut()
            .unwrap()
            .write_all(&[command])
            .unwrap();
    }

    fn request(&mut self, frame: u8, short: bool) {
        let now = Instant::now();
        let offer = Offer {
            layout: WindowImageLayout {
                frame: frame.into(),
                size: Size {
                    width: WIDTH,
                    height: HEIGHT,
                },
                stride: WIDTH as u32 * 4,
                format: 1,
            },
            damage: Rect {
                x: 0,
                y: 0,
                width: WIDTH,
                height: HEIGHT,
            },
            deadline: now + TIMEOUT,
        };
        let req = self
            .receiver
            .as_mut()
            .unwrap()
            .begin(self.scope, offer, now)
            .unwrap();
        assert_eq!(req.bytes, BYTES);
        self.signal(frame | if short { 128 } else { 0 });
    }

    fn transfer(&mut self, frame: u8, short: bool) {
        self.request(frame, short);
        let rx = self.receiver.as_mut().unwrap();
        let turns = (BYTES + 16).div_ceil(CHUNK);
        for i in 1..=turns {
            until(|| {
                let step = rx.turn(self.scope, Instant::now()).unwrap();
                if step == Step::Waiting {
                    return false;
                }
                assert_eq!(
                    step,
                    if i == turns && !short {
                        Step::Complete
                    } else {
                        Step::Progress
                    }
                );
                true
            });
        }
    }

    fn picture(&mut self, frame: u8) -> WindowImageRef {
        self.transfer(frame, false);
        let rx = self.receiver.as_mut().unwrap();
        rx.publish(self.scope).unwrap();
        let image = rx
            .reference(self.scope, EngineInstance::next().unwrap())
            .unwrap();
        assert_eq!(image.bytes(), [frame, 0x93, 0x55, 0xff].repeat(BYTES / 4));
        image
    }

    fn revoke(&mut self) {
        let mut receiver = self.receiver.take().unwrap();
        receiver.close();
        assert_eq!(
            receiver.turn(self.scope, Instant::now()),
            Err(Failure::Closed)
        );
    }

    fn try_retire(&mut self) -> bool {
        if self.debit.is_none() {
            return true;
        }
        if self.receiver.is_some() || self.writer.try_wait().unwrap().is_none() {
            return false;
        }
        self.debit.take().unwrap().retired();
        true
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if let Some(debit) = self.debit.take() {
            drop(self.receiver.take());
            // No receipt from this owner. Even later cleanup by the test
            // harness cannot give this credit to another launch.
            drop(debit);
            let _ = self.writer.kill();
            let _ = self.writer.wait();
        }
    }
}

fn quota_full() {
    // The runner lowers only its own quota to two creation debits.
    let failure = queue_test::pair().err().expect("unexpected quota headroom");
    assert_eq!(
        failure.raw_os_error(),
        Some(rustix::io::Errno::MFILE.raw_os_error())
    );
}

#[test]
#[ignore = "run tools/probes/t461/check-confined.sh in a fresh IPC namespace"]
fn writer_lifetime_through_panel_revocation() {
    let extent = ResidentPixels::extent(BYTES).unwrap();
    let image = ((BYTES as u64).next_multiple_of(4096) + 4096).max(extent as u64);
    let cost = QUEUE + 2 * image;
    let total = ImageBudget::new(2 * cost);
    let panel = total.within(cost);
    let entry = total.within(cost);
    let window = entry.within(cost);
    let component = Target::Component(SurfaceId::new(1, 1));
    let (mut a, duplicate) = Lane::launch(&panel, component, 1, true);
    let mut duplicate = duplicate.unwrap();
    assert_ne!(a.writer.id(), duplicate.writer.id());
    let mut b = Lane::start(&window, Target::Window(SurfaceId::new(2, 1)), 2);
    assert_eq!(
        (total.used(), panel.used(), window.used()),
        (2 * cost, cost, cost)
    );
    quota_full();

    let held = a.picture(1);
    a.request(2, false);
    until(|| a.reader().depth().unwrap() == 2);
    for frame in 1..=8 {
        drop(b.picture(frame));
        assert_eq!(a.reader().depth().unwrap(), 2);
    }
    a.revoke();
    total.check_disposals();
    assert!(!a.try_retire());
    assert_eq!(panel.used(), QUEUE + image);
    assert_eq!(total.used(), cost + QUEUE + image);
    assert_eq!(
        panel.reserve(image + 1).err(),
        Some(RingRefusedReason::LimitReached)
    );
    quota_full();
    let previous = b.picture(9);
    a.writer.kill().unwrap();
    until(|| a.try_retire());
    assert!(a.try_retire());
    assert_eq!(
        a.writer.try_wait().unwrap().unwrap().signal(),
        Some(rustix::process::Signal::KILL.as_raw())
    );
    // The original child is reaped and the receiver is gone. Its copy
    // still occupies a kernel creation slot and the whole queue debit.
    assert!(!duplicate.try_retire());
    quota_full();
    assert_eq!(panel.used(), QUEUE + image);
    assert_eq!(
        panel.reserve(image + 1).err(),
        Some(RingRefusedReason::LimitReached)
    );
    duplicate.signal(0);
    until(|| duplicate.try_retire());
    assert!(duplicate.writer.try_wait().unwrap().unwrap().success());
    assert_eq!(panel.used(), image);
    drop(panel.reserve(image + 1).unwrap());
    assert_eq!(total.used(), cost + image);
    assert_eq!(held.bytes(), [1, 0x93, 0x55, 0xff].repeat(BYTES / 4));
    drop(held);
    total.check_disposals();
    assert_eq!(panel.used(), 0);

    let mut next = Lane::start(&panel, component, 3);
    drop(next.picture(1));
    quota_full();
    // This time reap first. The local queue is still live.
    next.signal(0);
    until(|| next.writer.try_wait().unwrap().is_some_and(|s| s.success()));
    assert!(!next.try_retire());
    assert_eq!(panel.used(), cost);
    quota_full();
    next.revoke();
    assert!(next.try_retire());
    total.check_disposals();
    assert_eq!(panel.used(), 0);

    b.transfer(10, true);
    let rx = b.receiver.as_mut().unwrap();
    assert!(matches!(rx.publish(b.scope), Err(Failure::Incomplete)));
    assert_eq!(
        rx.turn(b.scope, Instant::now() + TIMEOUT),
        Err(Failure::Deadline)
    );
    b.revoke();
    total.check_disposals();
    assert_eq!(window.used(), QUEUE + image);
    assert_eq!(previous.bytes(), [9, 0x93, 0x55, 0xff].repeat(BYTES / 4));
    drop(previous);
    total.check_disposals();
    assert_eq!(total.used(), QUEUE);
    drop(b);
    assert_eq!(
        window.reserve(cost).err(),
        Some(RingRefusedReason::LimitPermanent)
    );
    assert_eq!(
        (total.used(), panel.used(), window.used()),
        (QUEUE, 0, QUEUE)
    );
    assert_eq!(entry.used(), QUEUE);
    assert_eq!(
        entry.within(cost).reserve(cost).err(),
        Some(RingRefusedReason::LimitPermanent)
    );
    assert_eq!(
        total.reserve(2 * cost).err(),
        Some(RingRefusedReason::LimitPermanent)
    );
    drop(panel.reserve(cost).unwrap());
    // Independent kernel control after harness cleanup. Accounting stays closed.
    let _first = queue_test::pair().unwrap();
    let _second = queue_test::pair().unwrap();
    quota_full();
    eprintln!(
        "panel+window={} revoke={} first_reaped={} reaped={image} boundary={} replacement=ok window=9 short=expired unproved={QUEUE}",
        2 * cost,
        QUEUE + image,
        QUEUE + image,
        image + 1
    );
}
