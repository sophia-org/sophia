//! Executable specification for the proposed non-image switch. No role
//! advertises these trial records. Keep the packet examples usable from C.

const VECTORS: &str = include_str!("support/transport-v1.txt");
const IDENTITY: [u64; 4] = [
    0x0807060504030201,
    0x100f0e0d0c0b0a09,
    0x1817161514131211,
    0x201f1e1d1c1b1a19,
];

fn valid(bytes: &[u8], rights: usize, stage: usize) -> bool {
    if bytes.len() != 72 || rights != usize::from(stage != 0) {
        return false;
    }
    let magic = [b"T1PR", b"T1OF", b"T1RD"][stage];
    bytes[..4] == 72u32.to_le_bytes()
        && &bytes[4..8] == magic
        && bytes[8..40]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(IDENTITY)
            .all(|(word, id)| u64::from_le_bytes(*word) == id)
        && bytes[40..].iter().copied().eq(33..=64)
}

#[test]
fn trial_descriptors_require_the_exact_binding_and_direction() {
    let mut checked = 0;
    for (stage, line) in VECTORS.lines().filter(|s| !s.starts_with('#')).enumerate() {
        let mut fields = line.split_whitespace();
        let name = fields.next().unwrap();
        let rights: usize = fields.next().unwrap().parse().unwrap();
        let hex = fields.next().unwrap();
        assert_eq!(hex.len(), 144);
        assert!(fields.next().is_none());
        let mut bytes: Vec<_> = (0..144)
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(name.as_bytes(), &bytes[4..8]);
        assert!(valid(&bytes, rights, stage));
        for i in 0..bytes.len() {
            bytes[i] ^= 1;
            assert!(!valid(&bytes, rights, stage));
            bytes[i] ^= 1;
            assert!(!valid(&bytes[..i], rights, stage));
        }
        for count in 0..=2 {
            assert_eq!(valid(&bytes, count, stage), count == rights);
        }
        assert!(!valid(&bytes, rights, (stage + 1) % 3));
        bytes.push(0);
        assert!(!valid(&bytes, rights, stage));
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Socket,
    Prepared,
    Offered,
    Ready,
    Draining,
    Confirming,
    Ring,
    Closed,
}
use Phase::*;

#[derive(Clone, Copy, Debug)]
enum Event {
    Prepare,
    Decline,
    Offer,
    ReadyReply,
    Barrier,
    SentByte,
    Clunk,
    Confirm,
    Revoke,
    Deadline,
    Fault,
}
use Event::*;

#[derive(Clone, Copy, Debug)]
struct Model {
    phase: Phase,
    available: usize,
    // A prior guarded reply and the final socket Rread, reduced to two bytes.
    remaining: u8,
    clunked: bool,
    // One accepted operation whose acknowledgement may be lost.
    effects: u8,
}

impl Model {
    fn start() -> Self {
        Self {
            phase: Socket,
            available: 1,
            remaining: 2,
            clunked: false,
            effects: 0,
        }
    }

    fn close(&mut self) {
        if !matches!(self.phase, Closed | Socket) {
            self.available += 1;
        }
        self.phase = Closed;
    }

    fn step(&mut self, event: Event) {
        match (self.phase, event) {
            (Closed, _) => (),
            (Socket, Prepare) if self.available > 0 => {
                self.available -= 1;
                self.phase = Prepared;
            }
            (Socket, Decline) => (),
            (Prepared, Decline) => {
                self.available += 1;
                self.phase = Socket;
            }
            (Prepared, Offer) => self.phase = Offered,
            (Offered, ReadyReply) => self.phase = Ready,
            (Ready, Barrier) => self.phase = Draining,
            (Draining, SentByte) => {
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.phase = Confirming;
                }
            }
            (Confirming, Clunk) if !self.clunked => self.clunked = true,
            (Confirming, Confirm) if self.clunked => self.phase = Ring,
            // The setup timer has no authority after confirmation.
            (Ring | Socket, Deadline) => (),
            _ => self.close(),
        }
    }

    fn deliver(&mut self) {
        if matches!(self.phase, Socket | Ring) {
            self.effects += 1;
        }
    }

    fn consistent(self) -> bool {
        self.available == usize::from(matches!(self.phase, Socket | Closed))
            && (!matches!(self.phase, Confirming | Ring) || self.remaining == 0)
            && (self.phase != Ring || self.clunked)
            && self.effects <= 1
    }
}

#[test]
fn the_last_socket_byte_and_first_mapped_reply_are_ordered() {
    let sequence = [
        Prepare, Offer, ReadyReply, Barrier, SentByte, SentByte, Clunk, Confirm,
    ];
    let mut m = Model::start();
    m.deliver();
    for event in sequence {
        assert!(m.consistent());
        for termination in [Revoke, Fault, Deadline, Decline] {
            let mut branch = m;
            branch.step(termination);
            let clean = matches!(
                (m.phase, termination),
                (Socket, Deadline | Decline) | (Prepared, Decline)
            );
            assert_eq!(branch.phase, if clean { Socket } else { Closed });
            if !clean {
                branch.deliver();
                branch.step(Prepare);
                assert_eq!(branch.phase, Closed);
            }
            branch.step(Fault);
            branch.step(Revoke);
            assert!(branch.consistent());
        }
        if !matches!(m.phase, Socket) {
            let mut early = m;
            early.deliver();
            assert_eq!(early.effects, 1);
        }
        m.step(event);
    }
    assert_eq!(m.phase, Ring);
    assert!(m.consistent());
    m.step(Deadline);
    assert_eq!(m.phase, Ring);
    m.step(Revoke);
    m.deliver();
    assert!(m.consistent());
    assert_eq!(m.effects, 1);
    // Mutant traces must fail even when the final phase looks legitimate.
    assert!(!Model { effects: 2, ..m }.consistent());
    assert!(!Model { available: 2, ..m }.consistent());
    assert!(
        !Model {
            remaining: 1,
            phase: Ring,
            available: 0,
            ..m
        }
        .consistent()
    );
}

#[test]
fn a_stalled_reader_cannot_occupy_a_second_clients_turn() {
    use std::collections::VecDeque;
    let mut queues = [VecDeque::from([0usize; 17]), VecDeque::from([1usize; 17])];
    let mut free = [0usize, 16];
    let mut blocked = [false; 2];
    let mut visits = [0; 2];
    for _ in 0..4 {
        for i in 0..2 {
            if blocked[i] || queues[i].is_empty() {
                continue;
            }
            visits[i] += 1;
            let count = 4.min(free[i]).min(queues[i].len());
            queues[i].drain(..count);
            free[i] -= count;
            blocked[i] = free[i] == 0;
        }
    }
    assert_eq!(visits, [1, 4]);
    assert_eq!([queues[0].len(), queues[1].len()], [17, 1]);
}

// Interleave wait registration, recheck and park with a publication and
// interest sample. Data and credit share the same five SC operations.
#[test]
fn rechecking_both_wait_interests_prevents_a_lost_publication() {
    for interest in [1, 2, 3] {
        for publication in [1, 2] {
            if interest & publication == 0 {
                continue;
            }
            for recheck in [false, true] {
                let mut missed = 0;
                for publish in 0..4 {
                    for sample in publish + 1..5 {
                        let mut ready = false;
                        let mut observed = false;
                        let mut armed = 0;
                        let mut notified = false;
                        let mut action = 0;
                        for step in 0..5 {
                            if step == publish {
                                ready = true;
                            } else if step == sample {
                                notified = armed & publication != 0;
                            } else {
                                match action {
                                    0 => armed = interest,
                                    1 => observed = recheck && ready,
                                    _ => observed |= notified,
                                }
                                action += 1;
                            }
                        }
                        missed += usize::from(!observed && !notified);
                    }
                }
                assert_eq!(missed == 0, recheck);
            }
        }
    }
}
