//! A synthetic launch with a real executable and a private namespace.
//! Supply both 9P conversations. No credentials, display or Session.
#![cfg(all(target_os = "linux", target_has_atomic = "64"))]
use sophia_application_client::protocol::{Body, Event, Record};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    thread,
    time::Duration,
};
const WAIT: Duration = Duration::from_secs(6);
const WINDOW: u64 = 0xa1;

use rustix::{
    fs::{self, FallocateFlags, MemfdFlags, SealFlags},
    net::{
        self, AddressFamily, SendAncillaryBuffer, SendAncillaryMessage, SendFlags, SocketAddrUnix,
        SocketFlags, SocketType,
        sockopt::{Timeout, set_socket_timeout},
    },
};
use sophia_application_client::protocol::Input;

use std::{
    collections::HashMap,
    fs::{DirBuilder, File as Handle},
    io::IoSlice,
    mem::MaybeUninit,
    os::{
        fd::{AsFd, AsRawFd},
        unix::{
            fs::{DirBuilderExt, FileExt},
            net::UnixListener,
            process::CommandExt,
        },
    },
    process::{Command, Stdio},
};

fn bytes(name: &str) -> Vec<u8> {
    let (_, s) = include_str!("../../../crates/sophia-application-client/tests/first-frame.tsv")
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .find(|(label, _)| *label == name)
        .unwrap();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn event(serial: u64, lease: u64, event: Event) -> Record {
    Record {
        serial,
        body: Body::Event {
            lease,
            time_us: serial * 10,
            event,
        },
    }
}

fn exchange(s: &mut UnixStream, ty: u8, reply: impl FnOnce(&[u8]) -> Vec<u8>) {
    let mut h = [0; 7];
    s.read_exact(&mut h).unwrap();
    assert_eq!(h[4], ty);
    let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
    assert!((7..=65536).contains(&n));
    let mut b = vec![0; n - 7];
    s.read_exact(&mut b).unwrap();
    let out = reply(&b);
    h[..4].copy_from_slice(&((out.len() + 7) as u32).to_le_bytes());
    h[4] += 1;
    s.write_all(&[&h[..], &out].concat()).unwrap();
}
// Check path, fid, mode, offset, size and bytes of each operation.
struct Script(UnixStream);
type Fid = [u8; 4];

impl Script {
    fn open(&mut self, path: &str, mode: u32) -> Fid {
        let mut fid = [0; 4];
        exchange(&mut self.0, 110, |b| {
            fid.copy_from_slice(&b[4..8]);
            let count = path.split('/').count();
            let mut names = (count as u16).to_le_bytes().to_vec();
            let mut qids = names.clone();
            for (i, name) in path.split('/').enumerate() {
                names.extend((name.len() as u16).to_le_bytes());
                names.extend(name.as_bytes());
                qids.push(if i + 1 < count { 128 } else { 0 });
                qids.extend([0; 12]);
            }
            assert_eq!(b[8..], names);
            qids
        });
        exchange(&mut self.0, 12, |b| {
            assert_eq!(b[..4], fid);
            assert_eq!(b[4..], mode.to_le_bytes());
            vec![0; 17]
        });
        fid
    }

    fn read(&mut self, fid: Fid, record: &[u8]) {
        exchange(&mut self.0, 116, |b| {
            let count = (record.len() as u32).to_le_bytes();
            assert_eq!(b, [&fid[..], &[0; 8], &count].concat());
            [&count[..], record].concat()
        });
    }

    fn write(&mut self, fid: Fid, record: &[u8]) {
        exchange(&mut self.0, 118, |b| {
            let count = (record.len() as u32).to_le_bytes();
            assert_eq!(b, [&fid[..], &[0; 8], &count, record].concat());
            count.to_vec()
        });
    }

    fn attach(&mut self) {
        exchange(&mut self.0, 100, |b| b.to_vec());
        exchange(&mut self.0, 104, |_| {
            let mut qid = vec![0; 13];
            qid[0] = 128;
            qid
        });
    }

    fn create(&mut self) -> Fid {
        let app = self.open("app-v1", 2);
        let record = |serial, body| Record { serial, body }.encode().unwrap();
        self.write(
            app,
            &record(
                1,
                Body::Create {
                    width: 540,
                    height: 352,
                },
            ),
        );
        app
    }
}

fn qid(kind: u8) -> Vec<u8> {
    let mut qid = vec![0; 13];
    qid[0] = kind;
    qid[5] = 1;
    qid
}

fn challenge() -> Vec<u8> {
    let mut b = vec![1, 0, 0, 0, 1, 0, 0, 0];
    b.extend(0..32);
    b
}

fn stream(s: UnixStream) -> Script {
    s.set_read_timeout(Some(WAIT)).unwrap();
    s.set_write_timeout(Some(WAIT)).unwrap();
    Script(s)
}

fn relay(mut s: Script) -> Script {
    s.attach();
    let rpc = s.open("rpc", 2);
    s.write(rpc, &challenge());
    s.read(rpc, &[1, 0, 0, 0, 0, 0, 0, 0]);
    for _ in 0..2 {
        exchange(&mut s.0, 120, |_| vec![]);
    }
    s
}

fn admit(s: &mut Script) {
    exchange(&mut s.0, 100, |b| b.to_vec());
    let mut auth = [0; 4];
    exchange(&mut s.0, 102, |b| {
        auth.copy_from_slice(&b[..4]);
        assert!(b.windows(11).any(|w| w == b"application"));
        qid(8)
    });
    s.read(auth, &challenge());
    exchange(&mut s.0, 116, |b| {
        assert_eq!(b[..4], auth);
        assert_eq!(b[4], 40);
        vec![8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
    });
    exchange(&mut s.0, 104, |b| {
        assert_eq!(b[4..8], auth);
        qid(128)
    });
    exchange(&mut s.0, 120, |b| {
        assert_eq!(b, auth);
        vec![]
    });
}

const CAP: usize = (1 << 20) - 4096;
const SLOTS: u8 = if cfg!(feature = "compare-three-slots") {
    3
} else {
    2
};

fn le(record: &mut [u8], at: usize, n: u64) {
    record[at..at + 8].copy_from_slice(&n.to_le_bytes());
}

fn source(channel: &Handle, id: u64, slots: u8, capacity: usize) -> Handle {
    let file = Handle::from(
        fs::memfd_create(
            "native-fixture",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )
        .unwrap(),
    );
    fs::fallocate(
        &file,
        FallocateFlags::empty(),
        0,
        slots as u64 * (capacity.next_multiple_of(4096) + 4096) as u64,
    )
    .unwrap();
    fs::fcntl_add_seals(&file, SealFlags::GROW | SealFlags::SHRINK).unwrap();
    let mut storage = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut storage);
    let fds = [file.as_fd()];
    assert!(control.push(SendAncillaryMessage::ScmRights(&fds)));
    let mut src = bytes("source");
    src[7] = b'2';
    le(&mut src, 40, id);
    le(&mut src, 48, id - 6);
    src[56] = slots;
    le(&mut src, 64, capacity as u64);
    assert_eq!(
        net::sendmsg(
            channel,
            &[IoSlice::new(&src)],
            &mut control,
            SendFlags::NOSIGNAL
        )
        .unwrap(),
        72
    );
    file
}

// File reads may wait concurrently. Delay the selected reply until the test
// requests it, without forcing any order between these journals.
struct Owner {
    role: Script,
    app: Fid,
    events: Fid,
    frames: Fid,
    pending: HashMap<Fid, [u8; 2]>,
    file: Handle,
    ring: Fid,
    id: u64,
    sequence: u64,
    extent: usize,
    first_frame: u64,
    serial: u64,
    colour: [u8; 4],
    size: (usize, usize),
}

impl Owner {
    fn respond(&mut self, tag: [u8; 2], kind: u8, body: &[u8]) {
        let size = ((body.len() + 7) as u32).to_le_bytes();
        self.role
            .0
            .write_all(&[&size[..], &[kind], &tag, body].concat())
            .unwrap();
    }
    fn receive(&mut self, read: bool) -> Option<(Fid, [u8; 2], Vec<u8>)> {
        let mut h = [0; 7];
        self.role.0.read_exact(&mut h).unwrap();
        let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
        assert!((23..=151).contains(&n));
        let mut b = vec![0; n - 7];
        self.role.0.read_exact(&mut b).unwrap();
        let fid = b[..4].try_into().unwrap();
        let tag = h[5..].try_into().unwrap();
        assert_eq!(b[4..12], [0; 8]);
        if h[4] == 116 {
            assert!(self.pending.insert(fid, tag).is_none());
            return None;
        }
        assert_eq!(h[4], 118);
        assert!(!read, "unexpected write before read {fid:?}");
        Some((fid, tag, b.split_off(16)))
    }
    fn reply(&mut self, fid: Fid, data: &[u8]) {
        while !self.pending.contains_key(&fid) {
            self.receive(true);
        }
        let tag = self.pending.remove(&fid).unwrap();
        self.respond(
            tag,
            117,
            &[&(data.len() as u32).to_le_bytes()[..], data].concat(),
        );
    }
    fn request(&mut self, fid: Fid, data: &[u8]) -> [u8; 2] {
        loop {
            if let Some((f, tag, b)) = self.receive(false) {
                assert_eq!(f, fid);
                assert_eq!(b, data);
                return tag;
            }
        }
    }
    fn write(&mut self, fid: Fid, data: &[u8], errno: Option<u32>) {
        let tag = self.request(fid, data);
        self.complete(tag, data, errno)
    }
    fn complete(&mut self, tag: [u8; 2], data: &[u8], errno: Option<u32>) {
        if let Some(e) = errno {
            self.respond(tag, 7, &e.to_le_bytes());
        } else {
            self.respond(tag, 119, &(data.len() as u32).to_le_bytes());
        }
    }
    fn event(&mut self, serial: u64, lease: u64, e: Event) {
        let r = event(serial, lease, e);

        self.reply(self.events, &r.encode().unwrap());
        if e.needs_ack() {
            self.write(
                self.events,
                &Record {
                    serial,
                    body: Body::Ack,
                }
                .encode()
                .unwrap(),
                None,
            );
        }
    }
    // Cross a size boundary. The first attempt may be backpressured
    // before admission and then refused for budget. Only the latter
    // changes the number and geometry. Hold a late Presented across
    // Ready, discard and the first full frame on the replacement.
    fn grow(
        &mut self,
        channel: &Handle,
        frame: u64,
        serial: u64,
        step: usize,
        retry: Option<usize>,
    ) {
        let old = self.id;
        let mut number = if old == 37 { 8 } else { 10 };
        let mut req = bytes("request");
        req[7] = b'2';
        req[56] = SLOTS;
        le(&mut req, 40, number);
        le(&mut req, 64, (step - 4096) as u64);
        if retry.is_some() {
            self.write(self.ring, &req, Some(11));
        }
        self.write(self.ring, &req, None);
        let (slots, capacity) = if let Some(exact) = retry {
            self.sequence += 1;
            let mut refused = bytes("granted");
            refused[7] = b'2';
            refused[8] = 3;
            refused[40..].fill(0);
            le(&mut refused, 56, self.sequence);
            le(&mut refused, 64, number);
            refused[104] = 1;
            self.reply(self.ring, &refused);
            number += 1;
            le(&mut req, 40, number);
            le(&mut req, 56, 2);
            le(&mut req, 64, exact as u64);
            self.write(self.ring, &req, None);
            (2, exact)
        } else {
            (SLOTS, step - 4096)
        };
        let id = old + 1;
        self.sequence += 1;
        let mut g = bytes("granted");
        g[7] = b'2';
        for (off, n) in [
            (40, id),
            (48, id - 6),
            (56, self.sequence),
            (64, number),
            (72, slots as u64),
            (80, capacity as u64),
            (96, 0),
        ] {
            le(&mut g, off, n);
        }
        // First source arrived before its grant. Send these after it.
        self.reply(self.ring, &g);
        let file = source(channel, id, slots, capacity);
        let mut mapped = bytes("mapped");
        mapped[7] = b'2';
        le(&mut mapped, 40, id);
        le(&mut mapped, 48, id - 6);
        self.write(self.ring, &mapped, None);
        fs::fcntl_add_seals(&file, SealFlags::FUTURE_WRITE | SealFlags::SEAL).unwrap();
        self.sequence += 1;
        let mut ready = bytes("ringready");
        ready[7] = b'2';
        le(&mut ready, 40, id);
        le(&mut ready, 48, id - 6);
        le(&mut ready, 56, self.sequence);
        le(&mut ready, 64, number);
        self.reply(self.ring, &ready);
        mapped[8] = 5;
        le(&mut mapped, 40, old);
        le(&mut mapped, 48, old - 6);
        self.write(self.ring, &mapped, None);
        self.id = id;
        self.extent = capacity.next_multiple_of(4096) + 4096;
        self.file = file;
        self.first_frame = frame;
        self.offer(frame, serial);
        self.sequence += 1;
        ready[8] = 5;
        le(&mut ready, 40, old);
        le(&mut ready, 48, old - 6);
        le(&mut ready, 56, self.sequence);
        le(&mut ready, 64, 0);
        ready[104] = 4;
        self.reply(self.ring, &ready);
        if retry.is_some() {
            self.show(frame - 1);
        }
        self.settle(frame);
        self.show(frame);
    }
    fn offer_bytes(&self, frame: u64, configure: u64, size: (usize, usize)) -> Vec<u8> {
        let (width, height) = size;
        let generation = 2 * (frame + 1 - self.first_frame);
        let mut offer = bytes("offer");
        le(&mut offer, 8, frame);
        le(&mut offer, 16, configure);
        for i in [24, 40] {
            le(&mut offer, i, width as u64 | (height as u64) << 32);
        }
        le(&mut offer, 48, self.id | 1 << 32);
        le(&mut offer, 56, generation);
        offer
    }
    fn offer(&mut self, frame: u64, configure: u64) {
        self.check_offer(frame, configure, self.size, None);
    }

    fn check_offer(
        &mut self,
        frame: u64,
        configure: u64,
        size: (usize, usize),
        errno: Option<u32>,
    ) {
        let (width, height) = size;
        let generation = 2 * (frame + 1 - self.first_frame);
        let offer = self.offer_bytes(frame, configure, size);
        if frame == 13 {
            self.write(self.frames, &offer, Some(11));
        }
        let tag = self.request(self.frames, &offer);
        let mut word = [0; 8];
        self.file
            .read_exact_at(&mut word, self.extent as u64)
            .unwrap();
        assert_eq!(u64::from_le_bytes(word), generation);
        let mut actual = vec![0; width * height * 4];
        self.file
            .read_exact_at(&mut actual, (self.extent + 4096) as u64)
            .unwrap();
        for (at, pixel) in actual.chunks_exact(4).enumerate() {
            assert_eq!(pixel, self.colour, "frame {frame}, pixel {at}");
        }
        eprintln!(
            "checked frame {frame} {width}x{height} BGRA={:02x?}",
            self.colour
        );
        self.complete(tag, &offer, errno);
    }
    fn settle(&mut self, frame: u64) {
        for key in ["accepted", "released"] {
            let mut r = bytes(key);
            le(&mut r, 8, self.serial);
            self.serial += 1;
            if key == "accepted" {
                le(&mut r, 16, frame);
            } else {
                le(&mut r, 16, self.id | 1 << 32);
                le(&mut r, 24, 2 * (frame + 1 - self.first_frame));
            }
            self.reply(self.frames, &r);
        }
    }
    fn show(&mut self, frame: u64) {
        let mut r = bytes("presented");
        le(&mut r, 8, self.serial);
        self.serial += 1;
        le(&mut r, 16, frame);
        self.reply(self.frames, &r);
    }
    fn frame(&mut self, frame: u64, configure: u64) {
        self.offer(frame, configure);
        self.settle(frame);
        self.show(frame);
    }
    // Refusing both attempts must leave the old mapping usable. A later
    // unanswered allocation must not keep the owner from closing the window.
    fn refused_growth_then_close(&mut self, serial: u64, number: u64) {
        self.event(
            serial,
            0,
            Event::Configure {
                width: 2560,
                height: 1440,
                scale: 120,
            },
        );
        let mut req = bytes("request");
        req[7] = b'2';
        for (n, slots, capacity) in [
            (number, SLOTS, (16 << 20) - 4096),
            (number + 1, 2, 2560 * 1440 * 4),
        ] {
            le(&mut req, 40, n);
            req[56] = slots;
            le(&mut req, 64, capacity);
            self.write(self.ring, &req, None);
            self.sequence += 1;
            let mut refused = bytes("granted");
            refused[7] = b'2';
            refused[8] = 3;
            refused[40..].fill(0);
            le(&mut refused, 56, self.sequence);
            le(&mut refused, 64, n);
            refused[104] = 2;
            self.reply(self.ring, &refused);
        }
        self.event(
            serial + 1,
            0,
            Event::Configure {
                width: 540,
                height: 352,
                scale: 120,
            },
        );
        self.size = (540, 352);
        self.frame(25, serial + 1);
        self.event(
            serial + 2,
            0,
            Event::Configure {
                width: 2048,
                height: 1200,
                scale: 120,
            },
        );
        le(&mut req, 40, number + 2);
        req[56] = SLOTS;
        le(&mut req, 64, (16 << 20) - 4096);
        // Delivery of Rwrite can lag submission. Then Session spends its
        // whole 2 s validation interval waiting for memory. The old mapping
        // must still work and reason 3 must not trigger an exact-size retry.
        let tag = self.request(self.ring, &req);
        thread::sleep(Duration::from_millis(1100));
        self.complete(tag, &req, None);
        thread::sleep(Duration::from_millis(2100));
        self.sequence += 1;
        let mut refused = bytes("granted");
        refused[7] = b'2';
        refused[8] = 3;
        refused[40..].fill(0);
        le(&mut refused, 56, self.sequence);
        le(&mut refused, 64, number + 2);
        refused[104] = 3;
        self.reply(self.ring, &refused);
        self.event(
            serial + 3,
            0,
            Event::Configure {
                width: 540,
                height: 352,
                scale: 120,
            },
        );
        self.offer(26, serial + 3);
        self.settle(26); // Hold Presented until the request hits its backoff cap.

        // No place for an answer. Ten unadmitted attempts, with the same
        // bytes each time, must reach a one-second backoff. Allow for
        // clock rounding and the time spent writing the last refusal.
        self.event(
            serial + 4,
            0,
            Event::Configure {
                width: 2048,
                height: 1200,
                scale: 120,
            },
        );
        le(&mut req, 40, number + 3);
        for _ in 0..9 {
            self.write(self.ring, &req, Some(11));
        }
        let tag = self.request(self.ring, &req);
        let start = std::time::Instant::now();
        self.complete(tag, &req, Some(11));
        let tag = self.request(self.ring, &req);
        let quiet = start.elapsed();
        assert!(quiet >= Duration::from_millis(900));

        // The final Presented may free a place. Observe the wake separately
        // so a busy scheduler cannot fail a correct implementation.
        self.complete(tag, &req, Some(11));
        let wake = std::time::Instant::now();
        self.show(26);
        self.write(self.ring, &req, None);
        eprintln!(
            "retry after backoff {quiet:?}, after Presented {:?}",
            wake.elapsed()
        );
        self.sequence += 1;
        le(&mut refused, 56, self.sequence);
        le(&mut refused, 64, number + 3);
        self.reply(self.ring, &refused);

        // Delay presentation across a second accepted Configure, then
        // drain in order. Reusing a released slot must never turn a late
        // Presented into a release of the current generation.
        for i in 0..4 {
            let frame = 27 + 2 * i;
            for (step, width) in [(0, 540), (1, 600)] {
                let configure = serial + 5 + 2 * i + step;
                self.event(
                    configure,
                    0,
                    Event::Configure {
                        width,
                        height: 352,
                        scale: 120,
                    },
                );
                self.size = (width as usize, 352);
                self.offer(frame + step, configure);
                self.settle(frame + step);
            }
            self.show(frame);
            self.show(frame + 1);
        }
        self.recovery_and_close(serial + 12, number + 4, req, refused);
    }

    fn recovery_and_close(
        &mut self,
        serial: u64,
        number: u64,
        mut req: Vec<u8>,
        mut refused: Vec<u8>,
    ) {
        let large = Event::Configure {
            width: 2048,
            height: 1200,
            scale: 120,
        };
        let key = |code, down| {
            Event::Input(Input::Key {
                code,
                down,
                modifiers: 0,
                repeat: false,
            })
        };
        self.event(serial + 1, 7, key(57, false));
        let mut refuse = |owner: &mut Self, request| {
            owner.sequence += 1;
            le(&mut refused, 56, owner.sequence);
            le(&mut refused, 64, request);
            owner.reply(owner.ring, &refused);
        };
        self.event(serial + 2, 0, large);
        le(&mut req, 40, number);
        // A new size waits for storage. Input arrives both before and
        // after refusal. Neither update may disappear with the resize.
        self.write(self.ring, &req, None);
        self.event(serial + 3, 7, key(14, true));
        self.colour = BLUE;
        refuse(self, number);
        let old = self.size;
        self.check_offer(35, serial, old, None);
        self.event(serial + 4, 7, key(14, false));
        self.event(serial + 5, 7, key(57, true));
        self.colour = GREEN;
        // Withhold the release until a newer, fitting size has been
        // acknowledged. Only the last picture answers this new size.
        self.event(
            serial + 6,
            0,
            Event::Configure {
                width: 540,
                height: 352,
                scale: 120,
            },
        );
        self.settle(35);
        self.show(35);
        self.check_offer(36, serial, old, None);
        self.settle(36);
        self.show(36);
        self.size = (540, 352);
        self.frame(37, serial + 6);
        self.event(serial + 7, 0, large);
        le(&mut req, 40, number + 1);
        self.write(self.ring, &req, None);
        refuse(self, number + 1);

        // The refused size is the oldest unanswered one. A second,
        // fitting Configure retires before its offer reaches Session.
        self.event(
            serial + 8,
            0,
            Event::Configure {
                width: 580,
                height: 352,
                scale: 120,
            },
        );
        let stale = self.offer_bytes(38, serial + 8, (580, 352));
        let tag = self.request(self.frames, &stale);
        self.event(serial + 9, 0, large);
        self.complete(tag, &stale, Some(116));
        le(&mut req, 40, number + 2);
        self.write(self.ring, &req, None);
        self.event(serial + 10, 7, key(14, true));
        self.colour = BLUE;
        refuse(self, number + 2);
        // The last accepted size survived both refusals. The stale draw
        // spent a generation and overwrote the slot, so repaint it all.
        self.check_offer(39, serial + 6, self.size, None);
        self.settle(39);
        self.show(39);
        self.event(serial + 11, 0, large);
        le(&mut req, 40, number + 3);
        let _unanswered = self.request(self.ring, &req);
        self.event(serial + 12, 0, Event::CloseRequested);
    }
    fn close(&mut self) {
        self.write(
            self.app,
            &Record {
                serial: 0,
                body: Body::Retire { window: WINDOW },
            }
            .encode()
            .unwrap(),
            None,
        );
        self.reply(
            self.app,
            &Record {
                serial: 2,
                body: Body::Retired {
                    window: WINDOW,
                    cause: 1,
                },
            }
            .encode()
            .unwrap(),
        );
    }
}

const RED: [u8; 4] = [0x21, 0x48, 0xa5, 255];
const BLUE: [u8; 4] = [0xce, 0x85, 0x17, 255];
const GREEN: [u8; 4] = [0x91, 0xbf, 0x38, 255];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Case {
    Draw,
    Escape,
    TooLarge,
    Budget,
    EarlyEnd,
    StaleRead,
    WrongWindow,
    StreamLostDuringRetirement,
    ChannelLostDuringRetirement,
    Logout,
}

// Allow the fixture to travel with a cross-built release binary.
fn rust_peer() -> std::ffi::OsString {
    std::env::var_os("SOPHIA_COLOUR_RS_PEER")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_sophia-colour-rs").into())
}

fn launched(case: Case) {
    let other = std::env::var_os("SOPHIA_COLOUR_PEER");
    let label = if other.is_some() {
        b"colour\nColour C".as_slice()
    } else {
        b"colour\nColour Rust".as_slice()
    };
    let exe = other.unwrap_or_else(rust_peer);
    let root = std::env::temp_dir().join(format!("colour-live-{}-{case:?}", std::process::id()));
    DirBuilder::new().mode(0o700).create(&root).unwrap();
    let roles = root.join("roles");
    std::fs::create_dir(&roles).unwrap();
    std::fs::write(root.join("discovery"),"sophia-namespace\t1\t1\t1\nendpoint\troles/application\t9p2000.L\tapplication\t1\t2\t3\tavailable\n").unwrap();
    let listener = UnixListener::bind(roles.join("application")).unwrap();
    set_socket_timeout(&listener, Timeout::Recv, Some(WAIT)).unwrap();
    let side = net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    net::bind(&side, &SocketAddrUnix::new(roles.join("alt.sock")).unwrap()).unwrap();
    net::listen(&side, 1).unwrap();
    set_socket_timeout(&side, Timeout::Recv, Some(WAIT)).unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let fd = a.as_raw_fd();
    assert!(fd > 2);
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        .arg("--native")
        .env("SOPHIA_LAUNCH_AUTH_FD", fd.to_string())
        .env("SOPHIA_NAMESPACE_DIR", &root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: only fcntl on the child's own copy of this test socket.
    #[allow(unsafe_code)]
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn().unwrap();
    let stderr = child.stderr.take().unwrap();
    let messages = thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut log = String::new();
        for line in BufReader::new(stderr).lines() {
            let line = line.unwrap();
            eprintln!("{line}");
            log.push_str(&line);
            log.push('\n');
        }
        log
    });
    drop(a);
    let relay = thread::spawn(move || relay(stream(b)));
    let mut s = stream(listener.accept().unwrap().0);
    admit(&mut s);
    let _relay = relay.join().unwrap();
    let pull = cfg!(feature = "experimental-pixel-pull");
    let file = s.open(
        if pull {
            "pixel-channel-pull-v1"
        } else {
            "pixel-channel-v2"
        },
        0,
    );
    let mut settings = bytes("settings");
    settings[64] = 3;
    settings[72..76].copy_from_slice(&2000u32.to_le_bytes());
    settings[76] = 8;
    settings[80..88].copy_from_slice(b"alt.sock");
    s.read(file, &settings);
    let mut channel = Handle::from(net::accept_with(&side, SocketFlags::CLOEXEC).unwrap());
    set_socket_timeout(&channel, Timeout::Recv, Some(WAIT)).unwrap();
    let mut hello = [0; 40];
    channel.read_exact(&mut hello).unwrap();
    let mut expected = bytes("hello");
    expected[4] = if pull { 19 } else { 2 };
    assert_eq!(hello[..], expected);
    s.read(file, &bytes("ready"));
    let app = s.create();
    s.read(
        app,
        &Record {
            serial: 1,
            body: Body::Created {
                request: 1,
                window: WINDOW,
            },
        }
        .encode()
        .unwrap(),
    );
    let label_fid = s.open("windows/00000000000000a1/label", 1);
    s.write(label_fid, label);
    let events = s.open("windows/00000000000000a1/events", 2);
    if case == Case::EarlyEnd {
        // Session ended the window before sending the first size. The
        // next operation must be a read of app-v1, with no Ack or Retire.
        s.read(
            events,
            &event(1, 0, Event::End { cause: 2 }).encode().unwrap(),
        );
        s.read(
            app,
            &Record {
                serial: 2,
                body: Body::Retired {
                    window: WINDOW,
                    cause: 2,
                },
            }
            .encode()
            .unwrap(),
        );
        let out = child.wait_with_output().unwrap();
        let log = messages.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(out.status.success() && out.stdout.is_empty(), "{log}");
        assert!(log.contains("close serial=1 reason=End cause=2"), "{log}");
        assert!(log.contains("retired window=161 cause=2"), "{log}");
        return;
    }
    let first = event(
        if pull { 1 } else { 11 },
        0,
        Event::Configure {
            width: 540,
            height: 352,
            scale: 120,
        },
    );
    s.read(events, &first.encode().unwrap());
    s.write(
        events,
        &Record {
            serial: if pull { 1 } else { 11 },
            body: Body::Ack,
        }
        .encode()
        .unwrap(),
    );
    #[cfg(feature = "experimental-pixel-pull")]
    if pull {
        let _owner = pull::exercise(s, app, events, &channel, case);
        return finish(child, messages, root, case);
    }
    let ring = s.open("windows/00000000000000a1/pixel-ring-v2", 2);
    let frames = s.open("windows/00000000000000a1/frames", 2);
    let mut req = bytes("request");
    req[7] = b'2';
    req[56] = SLOTS;
    le(&mut req, 64, CAP as u64);
    s.write(ring, &req);
    if case == Case::Budget {
        // No handle on either pre-grant refusal. Only one retry, with the
        // exact size, two slots and a fresh request number.
        for number in [7, 8] {
            if number == 8 {
                le(&mut req, 40, number);
                req[56] = 2;
                le(&mut req, 64, 540 * 352 * 4);
                s.write(ring, &req);
            }
            let mut refused = bytes("granted");
            refused[7] = b'2';
            refused[8] = 3;
            refused[40..].fill(0);
            le(&mut refused, 56, number + 2);
            le(&mut refused, 64, number);
            refused[104] = 1;
            s.read(ring, &refused);
        }
        s.write(
            app,
            &Record {
                serial: 0,
                body: Body::Retire { window: WINDOW },
            }
            .encode()
            .unwrap(),
        );
        s.read(
            app,
            &Record {
                serial: 2,
                body: Body::Retired {
                    window: WINDOW,
                    cause: 1,
                },
            }
            .encode()
            .unwrap(),
        );
        let out = child.wait_with_output().unwrap();
        let log = messages.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert!(out.status.success() && out.stdout.is_empty(), "{log}");
        assert!(log.contains("close reason=ring_refused"), "{log}");
        assert!(log.contains("retired window=161 cause=1"), "{log}");
        return;
    }
    let file = source(&channel, 37, SLOTS, CAP);
    let mut g = bytes("granted");
    g[7] = b'2';
    g[72] = SLOTS;
    le(&mut g, 80, CAP as u64);
    le(&mut g, 96, 0);
    s.read(ring, &g);
    let mut m = bytes("mapped");
    m[7] = b'2';
    s.write(ring, &m);
    fs::fcntl_add_seals(&file, SealFlags::FUTURE_WRITE | SealFlags::SEAL).unwrap();
    let mut ready = bytes("ringready");
    ready[7] = b'2';
    s.read(ring, &ready);

    let mut owner = Owner {
        ring,
        id: 37,
        sequence: 10,
        extent: CAP + 4096,
        first_frame: 13,
        file,
        colour: RED,
        role: s,
        app,
        events,
        frames,
        pending: HashMap::new(),
        serial: 40,
        size: (540, 352),
    };
    let key = |code, down| {
        Event::Input(Input::Key {
            code,
            down,
            repeat: false,
            modifiers: 0,
        })
    };
    owner.offer(13, 11);
    let logout = matches!(
        case,
        Case::StreamLostDuringRetirement | Case::ChannelLostDuringRetirement
    );
    if logout || matches!(case, Case::StaleRead | Case::WrongWindow) {
        // A pending frames read becomes stale before End arrives on events.
        // Expect one app-v1 read and no Ack or Retire for an ended window.
        while !owner.pending.contains_key(&frames) || !owner.pending.contains_key(&events) {
            owner.receive(true);
        }
        let tag = owner.pending.remove(&frames).unwrap();
        owner.respond(tag, 7, &116u32.to_le_bytes());
        while !owner.pending.contains_key(&app) {
            owner.receive(true);
        }
        let wrong = case == Case::WrongWindow;
        // Logout can take away either channel before Retired arrives.
        match case {
            Case::StreamLostDuringRetirement => drop(owner),
            Case::ChannelLostDuringRetirement => drop(channel),
            _ => {
                owner.reply(
                    events,
                    &event(12, 0, Event::End { cause: 2 }).encode().unwrap(),
                );
                owner.reply(
                    app,
                    &Record {
                        serial: 2,
                        body: Body::Retired {
                            window: if wrong { WINDOW + 1 } else { WINDOW },
                            cause: 2,
                        },
                    }
                    .encode()
                    .unwrap(),
                );
            }
        }
        let deadline = std::time::Instant::now() + WAIT;
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("waiting for {case:?}");
            }
            thread::sleep(Duration::from_millis(5));
        }
        let out = child.wait_with_output().unwrap();
        let log = messages.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(out.status.code(), Some(i32::from(wrong)), "{log}");
        assert!(
            out.stdout.is_empty()
                && log.contains(if logout {
                    "disconnected"
                } else {
                    "reason=End cause=2"
                }),
            "{log}"
        );
        assert_eq!(
            log.matches("retired window=").count(),
            usize::from(!wrong && !logout),
            "{log}"
        );
        return;
    }
    owner.settle(13);
    owner.event(
        12,
        7,
        Event::Focus {
            keymap: 1,
            modifiers: 0,
            group: 0,
        },
    );
    owner.event(13, 7, key(57, true));
    owner.colour = BLUE;
    owner.offer(14, 11);
    owner.show(13); // Reuse after Released, with the older Shown still pending.
    match case {
        Case::Escape => owner.event(14, 7, key(1, true)), // frame 14 is still outstanding
        Case::TooLarge => owner.event(
            14,
            0,
            Event::Configure {
                width: 3841,
                height: 2160,
                scale: 120,
            },
        ),
        Case::Budget
        | Case::EarlyEnd
        | Case::StaleRead
        | Case::WrongWindow
        | Case::StreamLostDuringRetirement
        | Case::ChannelLostDuringRetirement => unreachable!(),
        Case::Logout => {}
        Case::Draw => {
            owner.settle(14);
            owner.show(14);
            owner.event(14, 7, key(57, false));
            owner.event(15, 7, key(14, true));
            owner.colour = RED;
            owner.frame(15, 11);
            owner.event(16, 7, key(14, false));
            owner.event(17, 9, Event::Input(Input::Enter { x: 410, y: 260 }));
            let button = |down| {
                Event::Input(Input::Button {
                    code: 272,
                    down,
                    modifiers: 0,
                    x: 410,
                    y: 260,
                })
            };
            owner.event(18, 9, button(true));
            owner.colour = BLUE;
            owner.frame(16, 11);
            owner.event(19, 9, button(false));
            owner.event(20, 9, Event::Input(Input::Leave));
            owner.event(21, 7, key(57, true));
            owner.colour = GREEN;
            owner.frame(17, 11);
            for (serial, width, height, scale, expected) in [
                (22, 1, 1, 120, (1, 1)),
                (23, 541, 351, 180, (812, 527)),
                (24, 1920, 1080, 120, (1920, 1080)),
            ] {
                owner.event(
                    serial,
                    0,
                    Event::Configure {
                        width,
                        height,
                        scale,
                    },
                );
                owner.size = expected;
                match serial {
                    22 => {
                        owner.offer(18, serial);
                        owner.settle(18);
                    }
                    23 => owner.grow(&channel, 19, serial, 2 << 20, Some(812 * 527 * 4)),
                    24 => owner.grow(&channel, 20, serial, 8 << 20, None),
                    _ => unreachable!(),
                }
            }
            owner.event(
                25,
                0,
                Event::Configure {
                    width: 540,
                    height: 352,
                    scale: 120,
                },
            );
            owner.size = (540, 352);
            owner.offer(21, 25);
            // Three sizes are acknowledged while one generation stays busy.
            for (serial, width) in [(26, 650), (27, 780), (28, 860)] {
                owner.event(
                    serial,
                    0,
                    Event::Configure {
                        width,
                        height: 500,
                        scale: 120,
                    },
                );
            }
            owner.settle(21);
            owner.show(21);
            owner.size = (650, 500);
            owner.frame(22, 26);
            owner.check_offer(23, 27, (780, 500), Some(116));
            owner.size = (860, 500);
            owner.frame(24, 28);
            owner.refused_growth_then_close(29, 11);
        }
    }
    if case != Case::Logout {
        owner.close();
    } else {
        // Wait for the next read. Closing immediately after sending Shown
        // can disconnect the application before it has consumed that reply.
        while !owner.pending.contains_key(&owner.frames) {
            owner.receive(true);
        }
        drop(owner);
        drop(channel);
    }
    finish(child, messages, root, case)
}

#[cfg(feature = "experimental-pixel-pull")]
#[path = "support/pull.rs"]
mod pull;

fn finish(
    mut child: std::process::Child,
    messages: thread::JoinHandle<String>,
    root: std::path::PathBuf,
    case: Case,
) {
    let deadline = std::time::Instant::now() + WAIT;
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("window did not exit after {case:?}");
        }
        thread::sleep(Duration::from_millis(5));
    }
    let out = child.wait_with_output().unwrap();
    std::fs::remove_dir_all(root).unwrap();
    let log = messages.join().unwrap();
    let c_peer = std::env::var_os("SOPHIA_COLOUR_PEER").is_some();
    if cfg!(feature = "experimental-pixel-pull") && case != Case::Draw {
        let reason = if c_peer {
            "COLOUR failed pull or window"
        } else if case == Case::Logout {
            "pull receipt"
        } else {
            "pull bind"
        };
        assert!(
            !out.status.success() && out.stdout.is_empty() && log.contains(reason),
            "{log}"
        );
        assert!(!log.contains("COLOUR released"), "{log}");
        return;
    }
    assert!(out.status.success() && out.stdout.is_empty(), "{log}");
    if cfg!(feature = "experimental-pixel-pull") {
        for needle in [
            if c_peer {
                "outcome frame=1 result=Superseded"
            } else {
                "outcome frame=1 result=Cancelled"
            },
            "released frame=1",
            "frame=2 configure=3",
            if c_peer {
                "outcome frame=2 result=Superseded"
            } else {
                "outcome frame=2 result=Cancelled"
            },
            "released frame=2",
            "frame=3 configure=3",
            "outcome frame=3 result=Accepted",
            "released frame=3",
            "retired window=161",
        ] {
            assert!(log.contains(needle), "{log}");
        }
        assert!(!log.contains("Shown"));
        return;
    }
    for needle in [
        "risks=desktop_stall,loss_of_desktop_session",
        "retry frame=13",
        "Shown frame=13",
    ] {
        assert!(log.contains(needle), "{log}");
    }
    if case != Case::Logout {
        assert!(log.contains("retired window=161 cause=1"), "{log}");
    }
    if case == Case::Draw {
        assert!(
            log.contains("stale frame=23") && log.contains("Shown frame=24"),
            "{log}"
        );
    }
    if case == Case::Logout {
        assert!(log.contains("COLOUR disconnected"), "{log}");
    }
    if case == Case::TooLarge {
        assert!(log.contains("reason=outside_grant"), "{log}");
    }
}

#[test]
#[ignore = "explicit launch fixture with fully backed Linux sources"]
fn native_colour() {
    check_launch(std::env::var_os("SOPHIA_COLOUR_PEER"));
    for case in [
        Case::Draw,
        Case::Escape,
        Case::TooLarge,
        Case::Budget,
        Case::Logout,
        Case::EarlyEnd,
        Case::StaleRead,
        Case::WrongWindow,
        Case::StreamLostDuringRetirement,
        Case::ChannelLostDuringRetirement,
    ] {
        if cfg!(feature = "experimental-pixel-pull")
            && !matches!(
                case,
                Case::Draw | Case::Escape | Case::TooLarge | Case::Logout | Case::EarlyEnd
            )
        {
            continue;
        }
        eprintln!("case {case:?}");
        launched(case);
    }
}

#[test]
fn requires_an_inherited_socket_above_stdio() {
    check_launch(None);
}

fn check_launch(other: Option<std::ffi::OsString>) {
    let exe = other.clone().unwrap_or_else(rust_peer);
    for value in [
        None,
        Some("0"),
        Some("1"),
        Some("2"),
        Some("-1"),
        Some("no-fd"),
    ] {
        let mut command = Command::new(&exe);
        command.env_clear().arg("--native");
        if let Some(s) = value {
            command.env("SOPHIA_LAUNCH_AUTH_FD", s);
        }
        let out = command.output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(if other.is_some() {
                "COLOUR failed launch"
            } else {
                "expected a Sophia native launch channel"
            })
        );
    }
}
