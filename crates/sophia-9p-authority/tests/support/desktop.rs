//! Independent input and frames connections to the private desktop role.
use super::*;
use sophia_9p_authority::{
    desktop::{Frame, LaunchOutcome, Service, View},
    driver::Outcome,
};
use std::sync::Arc;

const INPUT: usize = 0;
const FRAMES: usize = 1;
const EAGAIN: u32 = 11;
const EINVAL: u32 = 22;
const VIEW: View = View {
    topology: 1,
    scene: 5,
    output: 9,
};

/// kind, pressed, code, then x, y, horizontal and vertical.
fn event(head: (u8, u8, u32), view: View, tail: [i32; 4]) -> [u8; 48] {
    let mut bytes = [0; 48];
    bytes[0] = head.0;
    bytes[1] = head.1;
    bytes[4..8].copy_from_slice(&head.2.to_le_bytes());
    for (i, n) in [view.topology, view.scene, view.output].iter().enumerate() {
        bytes[8 + 8 * i..16 + 8 * i].copy_from_slice(&n.to_le_bytes());
    }
    for (i, n) in tail.iter().enumerate() {
        bytes[32 + 4 * i..36 + 4 * i].copy_from_slice(&n.to_le_bytes());
    }
    bytes
}

fn key() -> [u8; 48] {
    event((1, 1, 30), VIEW, [0; 4])
}

fn write(data: &[u8]) -> Vec<u8> {
    io_request(118, 1, data.len() as u32, data)
}

fn read(offset: u64, count: u32) -> Vec<u8> {
    let mut body = 1u32.to_le_bytes().to_vec();
    body.extend(offset.to_le_bytes());
    body.extend(count.to_le_bytes());
    frame(116, &body)
}

fn at(serial: u64, byte: u64) -> u64 {
    serial << 32 | byte
}

fn picture(view: View, fill: u8) -> Frame {
    Frame {
        view,
        width: 2,
        height: 1,
        pixels: Arc::new((fill..fill + 8).collect()),
    }
}

struct Trial {
    owner: Service,
    peers: [UnixStream; 2],
    writer: UnixStream,
}

impl Trial {
    fn new() -> Self {
        let (i, input) = UnixStream::pair().unwrap();
        let (f, frames) = UnixStream::pair().unwrap();
        let writer = frames.try_clone().unwrap();
        for c in [&i, &f] {
            c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        }
        let expires = Instant::now() + Duration::from_secs(15);
        Self {
            owner: Service::new(7, expires, VIEW.topology, Some(input), Some(frames)).unwrap(),
            peers: [i, f],
            writer,
        }
    }
    fn send(&mut self, peer: usize, wire: &[u8]) {
        self.peers[peer].write_all(wire).unwrap();
        self.owner.pump().unwrap();
    }
    /// The reply type and body. A waiting read has none until the owner decides.
    fn reply(&mut self, peer: usize) -> (u8, Vec<u8>) {
        for _ in 0..2 {
            self.owner.pump().unwrap();
        }
        let mut h = [0; 7];
        self.peers[peer].read_exact(&mut h).unwrap();
        let mut data = vec![0; u32::from_le_bytes(h[..4].try_into().unwrap()) as usize - 7];
        self.peers[peer].read_exact(&mut data).unwrap();
        (h[4], data)
    }
    /// Zero expects success and returns the body after any Rread count.
    fn call(&mut self, peer: usize, wire: &[u8], errno: u32) -> Vec<u8> {
        self.send(peer, wire);
        let (kind, mut data) = self.reply(peer);
        if errno != 0 {
            assert_eq!((kind, data.as_slice()), (RLERROR, &errno.to_le_bytes()[..]));
        } else {
            assert_eq!(kind, wire[4] + 1, "reply {data:?}");
            if wire[4] == 116 {
                let count = data.drain(..4).collect::<Vec<_>>();
                assert_eq!(count, (data.len() as u32).to_le_bytes());
            }
        }
        data
    }
    fn open(&mut self, peer: usize) {
        let names = ["input-v1", "frames-v1"];
        let flags = [2, 0];
        self.call(peer, &tversion(), 0);
        self.call(peer, &tattach(0, b"", b"other", 0), EACCES);
        self.call(peer, &tattach(0, b"", b"", 0), 0);
        self.call(peer, &tattach(2, b"", b"", 0), 16);
        self.call(peer, &walk(0, 1, &[names[1 - peer]]), 2);
        self.call(peer, &walk(0, 1, &[names[peer]]), 0);
        self.call(peer, &tlopen(1, flags[1 - peer]), EACCES);
        self.call(peer, &tlopen(1, flags[peer]), 0);
    }
    fn ready() -> Self {
        let mut trial = Self::new();
        trial.open(INPUT);
        trial.open(FRAMES);
        trial
    }
    /// The 16-byte result: sequence, then 1 for applied or 2, then the cause.
    fn result(&mut self, sequence: u64, outcome: Outcome) {
        let (kind, data) = self.reply(INPUT);
        let mut expected = 16u32.to_le_bytes().to_vec();
        expected.extend(sequence.to_le_bytes());
        expected.extend(if outcome == Outcome::Applied { 1u32 } else { 2 }.to_le_bytes());
        expected.extend((outcome as u32).to_le_bytes());
        assert_eq!((kind, data), (117, expected));
    }
    fn ended(&mut self) -> bool {
        (0..3).any(|_| self.owner.pump().is_err()) && self.owner.pump().is_err()
    }
}

#[test]
fn each_right_reaches_only_its_own_file_and_frames_stay_read_only() {
    let mut t = Trial::ready();
    t.send(FRAMES, &write(&key()));
    assert_eq!(t.reply(FRAMES).0, RLERROR);
    assert!(t.owner.commit(|_, _| Outcome::Applied).is_none());
    // An event-sized read is not a result, and the input stream has no image.
    t.call(INPUT, &read(0, 48), EINVAL);
    t.call(INPUT, &read(at(1, 0), 16), EINVAL);
    t.owner.publish(picture(VIEW, 1)).unwrap();
    t.call(INPUT, &read(0, 16), 0);

    let (c, input) = UnixStream::pair().unwrap();
    let expires = Instant::now() + Duration::from_secs(15);
    let mut alone = Service::new(8, expires, 1, Some(input), None).unwrap();
    assert!(alone.publish(picture(VIEW, 1)).is_err());
    assert!(Service::new(9, expires, 1, None, None).is_err());
    drop(c);
}

#[test]
fn capture_freezes_first_publication_and_ends_on_resync() {
    let mut t = Trial::new();
    let expires = Instant::now() + Duration::from_secs(15);
    t.owner = Service::capture(7, expires, VIEW.topology, t.writer.try_clone().unwrap()).unwrap();
    t.call(FRAMES, &tversion(), 0);
    t.call(FRAMES, &tattach(0, b"", b"", 0), 0);
    for wrong in ["frames-v1", "input-v1", "launch-v1"] {
        t.call(FRAMES, &walk(0, 1, &[wrong]), 2);
    }
    t.call(FRAMES, &walk(0, 1, &["capture-v1"]), 0);
    t.call(FRAMES, &tlopen(1, 2), EACCES);
    t.call(FRAMES, &tlopen(1, 0), 0);
    t.call(FRAMES, &read(0, 48), EAGAIN);
    t.owner.publish(picture(VIEW, 1)).unwrap();
    for fill in [10, 20] {
        t.owner.publish(picture(VIEW, fill)).unwrap();
        let header = t.call(FRAMES, &read(0, 48), 0);
        assert_eq!(&header[24..28], &1u32.to_le_bytes());
        assert_eq!(
            t.call(FRAMES, &read(at(1, 0), 8), 0),
            (1..=8).collect::<Vec<_>>()
        );
    }
    assert!(t.owner.resync(VIEW.topology + 1).is_err());
    assert!(t.ended());
}

#[test]
fn malformed_events_are_refused_and_reserve_nothing() {
    let mut t = Trial::ready();
    let zero = |field: usize| {
        let mut ids = [VIEW.topology, VIEW.scene, VIEW.output];
        ids[field] = 0;
        let [topology, scene, output] = ids;
        let view = View {
            topology,
            scene,
            output,
        };
        event((1, 1, 30), view, [0; 4])
    };
    let mut reserved = key();
    reserved[3] = 1;
    for bad in [
        reserved,
        event((1, 2, 30), VIEW, [0; 4]),
        event((1, 1, 0), VIEW, [0; 4]),
        event((1, 1, 768), VIEW, [0; 4]),
        event((1, 1, 30), VIEW, [1, 0, 0, 0]),
        event((2, 1, 271), VIEW, [0; 4]),
        event((2, 1, 277), VIEW, [0; 4]),
        event((2, 1, 272), VIEW, [0, 0, 0, 120]),
        event((3, 0, 1), VIEW, [0; 4]),
        event((3, 1, 0), VIEW, [0; 4]),
        event((4, 0, 0), VIEW, [0, 0, 120, 120]),
        event((4, 0, 0), VIEW, [0, 0, 0, 60]),
        event((4, 0, 0), VIEW, [0; 4]),
        event((4, 1, 0), VIEW, [0, 0, 0, 120]),
        event((5, 0, 0), VIEW, [0; 4]),
        zero(0),
        zero(1),
        zero(2),
    ] {
        t.call(INPUT, &write(&bad), EINVAL);
    }
    t.call(INPUT, &write(&key()[..47]), EINVAL);
    t.call(INPUT, &write(&[&key()[..], &[0]].concat()), EINVAL);
    // Pause is the owner's stop key.
    t.call(INPUT, &write(&event((1, 1, 119), VIEW, [0; 4])), EACCES);
    assert!(t.owner.commit(|_, _| Outcome::Applied).is_none());
    assert!(t.call(INPUT, &read(0, 16), 0).is_empty());

    for good in [
        key(),
        event((2, 1, 272), VIEW, [12, 34, 0, 0]),
        event((3, 0, 0), VIEW, [-1, 0, 0, 0]),
        event((4, 0, 0), VIEW, [3, 4, -120, 0]),
    ] {
        assert_eq!(t.call(INPUT, &write(&good), 0), 48u32.to_le_bytes());
        t.call(INPUT, &write(&key()), EAGAIN);
        t.owner.commit(|_, _| Outcome::Applied).unwrap();
        // The cell stays occupied until the result is read.
        t.call(INPUT, &write(&key()), EAGAIN);
        assert_eq!(t.call(INPUT, &read(0, 16), 0).len(), 16);
    }
}

#[test]
fn a_result_read_waits_for_the_decision_and_a_new_topology_settles_it() {
    let mut t = Trial::ready();
    t.call(INPUT, &write(&key()), 0);
    assert!(!t.owner.result_requested().unwrap());
    t.send(INPUT, &read(0, 16));
    assert!(t.owner.result_requested().unwrap());
    t.peers[INPUT].set_nonblocking(true).unwrap();
    assert!(t.peers[INPUT].read(&mut [0]).is_err());
    t.peers[INPUT].set_nonblocking(false).unwrap();
    assert_eq!(
        t.owner.commit(|_, sequence| {
            assert_eq!(sequence, 1);
            Outcome::Protected
        }),
        Some((1, Outcome::Protected))
    );
    t.result(1, Outcome::Protected);
    assert!(t.owner.result_requested().is_err());

    t.call(INPUT, &write(&key()), 0);
    assert!(!t.owner.result_requested().unwrap());
    t.send(INPUT, &read(0, 16));
    assert!(t.owner.resync(1).is_err());
    t.owner.resync(2).unwrap();
    assert!(t.owner.commit(|_, _| Outcome::Applied).is_none());
    t.result(2, Outcome::EpochChanged);

    // The same fid still works. An event that names the old topology is
    // queued and then refused without reaching the owner's scene.
    t.call(INPUT, &write(&key()), 0);
    let stale = t
        .owner
        .commit(|_, _| unreachable!("stale topology reached the scene"));
    assert_eq!(stale, Some((3, Outcome::EpochChanged)));
    t.send(INPUT, &read(0, 16));
    t.result(3, Outcome::EpochChanged);
    let current = View {
        topology: 2,
        ..VIEW
    };
    t.call(INPUT, &write(&event((1, 0, 30), current, [0; 4])), 0);
    t.owner.commit(|_, _| Outcome::Applied).unwrap();
    t.send(INPUT, &read(0, 16));
    t.result(4, Outcome::Applied);
}

#[test]
fn a_pinned_image_survives_supersession_and_old_offsets_are_refused() {
    let mut t = Trial::ready();
    t.call(FRAMES, &read(0, 48), EAGAIN);
    t.call(FRAMES, &read(at(1, 0), 8), ESTALE);
    let mut bad = picture(VIEW, 1);
    bad.width = 3;
    assert!(t.owner.publish(bad).is_err());
    t.owner.publish(picture(VIEW, 1)).unwrap();

    let header = |serial: u32, topology: u64| {
        let mut h = Vec::new();
        for n in [topology, VIEW.scene, VIEW.output] {
            h.extend(n.to_le_bytes());
        }
        for n in [serial, 2, 1, 8] {
            h.extend(n.to_le_bytes());
        }
        h.extend(b"XR24\0\0\0\0");
        h
    };
    t.call(FRAMES, &read(0, 47), EINVAL);
    assert_eq!(t.call(FRAMES, &read(0, 48), 0), header(1, 1));
    assert_eq!(
        t.call(FRAMES, &read(at(1, 0), 4096), 0),
        (1..9).collect::<Vec<u8>>()
    );
    // The shared core completes a zero-length read before dispatch.
    assert!(t.call(FRAMES, &read(at(1, 0), 0), 0).is_empty());
    t.call(FRAMES, &read(at(1, 0), 4097), EINVAL);
    t.call(FRAMES, &read(at(1, 9), 1), EINVAL);

    // A newer image does not replace the pin, and cannot be read through it.
    t.owner.publish(picture(VIEW, 50)).unwrap();
    assert_eq!(t.call(FRAMES, &read(at(1, 4), 2), 0), [5, 6]);
    t.call(FRAMES, &read(at(2, 0), 8), ESTALE);
    assert_eq!(t.call(FRAMES, &read(0, 48), 0), header(2, 1));
    t.call(FRAMES, &read(at(1, 0), 8), ESTALE);
    assert_eq!(
        t.call(FRAMES, &read(at(2, 0), 8), 0),
        (50..58).collect::<Vec<u8>>()
    );

    // A topology change withdraws the pin and the latest image at once.
    t.owner.resync(2).unwrap();
    t.call(FRAMES, &read(at(2, 0), 8), ESTALE);
    t.call(FRAMES, &read(0, 48), EAGAIN);
    assert!(t.owner.publish(picture(VIEW, 1)).is_err());
    let current = View {
        topology: 2,
        ..VIEW
    };
    t.owner.publish(picture(current, 9)).unwrap();
    assert_eq!(t.call(FRAMES, &read(0, 48), 0), header(3, 2));
    assert_eq!(t.call(FRAMES, &read(at(3, 6), 8), 0), [15, 16]);
}

#[test]
fn losing_either_stream_or_closing_either_file_ends_both_rights() {
    for lost in [INPUT, FRAMES] {
        for clunk in [false, true] {
            let mut t = Trial::ready();
            t.owner.publish(picture(VIEW, 1)).unwrap();
            t.call(INPUT, &write(&key()), 0);
            if clunk {
                t.peers[lost]
                    .write_all(&frame(120, &1u32.to_le_bytes()))
                    .unwrap();
            } else {
                t.peers[lost].shutdown(std::net::Shutdown::Both).unwrap();
            }
            assert!(t.ended(), "lost {lost} clunk {clunk}");
            assert!(t.owner.publish(picture(VIEW, 1)).is_err());
            let ended = t
                .owner
                .commit(|_, _| unreachable!("ended lease reached the scene"));
            assert_eq!(ended, Some((1, Outcome::GrantEnded)));
        }
    }
}

#[test]
fn backpressured_pixels_do_not_block_input_or_survive_resync() {
    let mut t = Trial::ready();
    t.owner.publish(picture(VIEW, 1)).unwrap();
    t.call(FRAMES, &read(0, 48), 0);
    // Fill the server send queue without consuming tags. Drain only this
    // prefix after changing topology, so the pending pixel reply must recheck.
    let mut prefix = 0;
    loop {
        match t.writer.write(&[0; 4096]) {
            Ok(n) if n > 0 => prefix += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            _ => panic!("could not fill frame socket"),
        }
    }
    assert!(prefix > 0);
    t.send(FRAMES, &read(at(1, 0), 8));
    t.call(INPUT, &write(&key()), 0);
    assert_eq!(
        t.owner.commit(|_, _| Outcome::Applied),
        Some((1, Outcome::Applied))
    );
    t.send(INPUT, &read(0, 16));
    t.result(1, Outcome::Applied);
    t.owner.resync(2).unwrap();
    t.peers[FRAMES].read_exact(&mut vec![0; prefix]).unwrap();
    // The core closes on a stale delivery guard. An Rread may be partial.
    assert!(t.ended());
    drop(t.writer);
    assert_eq!(t.peers[FRAMES].read(&mut [0; 1]).unwrap(), 0);
}

const ONE: [u8; 8] = 1u64.to_le_bytes();

/// The launch stream is peer 0. Peer 1 is an unrelated socket.
fn launcher() -> Trial {
    let (peer, stream) = UnixStream::pair().unwrap();
    let (spare, writer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let expires = Instant::now() + Duration::from_secs(15);
    let mut t = Trial {
        owner: Service::launch(7, expires, stream).unwrap(),
        peers: [peer, spare],
        writer,
    };
    t.call(0, &tversion(), 0);
    t.call(0, &tattach(0, b"", b"other", 0), EACCES);
    t.call(0, &tattach(0, b"", b"", 0), 0);
    for name in ["input-v1", "frames-v1"] {
        t.call(0, &walk(0, 1, &[name]), 2);
    }
    t.call(0, &walk(0, 1, &["launch-v1"]), 0);
    t.call(0, &tlopen(1, 0), EACCES);
    t.call(0, &tlopen(1, 2), 0);
    t
}

/// A waiting read has sent nothing after two more owner turns.
fn silent(t: &mut Trial) -> bool {
    for _ in 0..2 {
        t.owner.pump().unwrap();
    }
    t.peers[0].set_nonblocking(true).unwrap();
    let quiet = t.peers[0].read(&mut [0]).is_err();
    t.peers[0].set_nonblocking(false).unwrap();
    quiet
}

#[test]
fn a_launch_grant_takes_one_request_and_reports_one_outcome() {
    let mut t = launcher();
    assert!(!t.owner.claim_launch());
    assert!(t.owner.finish_launch(LaunchOutcome::Started).is_err());
    assert!(t.call(0, &read(0, 16), 0).is_empty());
    t.call(0, &read(0, 8), EINVAL);
    t.call(0, &read(8, 16), EINVAL);
    let malformed: [&[u8]; 5] = [
        &ONE[..7],
        &[1, 0, 0, 0, 0, 0, 0, 0, 0],
        &[0; 8],
        &2u64.to_le_bytes(),
        b"/bin/sh\0",
    ];
    for bad in malformed {
        t.call(0, &write(bad), EINVAL);
    }
    assert!(!t.owner.claim_launch());
    assert_eq!(t.call(0, &write(&ONE), 0), 8u32.to_le_bytes());
    t.call(0, &write(&ONE), 16);
    t.call(0, &write(&[0; 8]), EINVAL);
    // No input, image or topology exists on this service.
    assert!(t.owner.publish(picture(VIEW, 1)).is_err());
    assert!(t.owner.resync(2).is_err());
    assert!(t.owner.commit(|_, _| unreachable!("no input")).is_none());

    t.send(0, &read(0, 16));
    assert!(silent(&mut t));
    assert!(t.owner.finish_launch(LaunchOutcome::Started).is_err());
    assert!(t.owner.claim_launch());
    assert!(!t.owner.claim_launch());
    assert!(silent(&mut t));
    t.owner.finish_launch(LaunchOutcome::Denied).unwrap();
    assert!(t.owner.finish_launch(LaunchOutcome::Started).is_err());
    let mut expected = 16u32.to_le_bytes().to_vec();
    expected.extend(ONE);
    expected.extend([3, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(t.reply(0), (117, expected));
    // The outcome is read once. The grant never takes a second request.
    assert!(t.call(0, &read(0, 16), 0).is_empty());
    t.call(0, &write(&ONE), 16);
    assert!(!t.owner.claim_launch());

    // The desktop rights have no launch file and nothing to claim.
    let mut desktop = Trial::ready();
    for peer in [INPUT, FRAMES] {
        desktop.call(peer, &walk(0, 2, &["launch-v1"]), 2);
    }
    assert!(!desktop.owner.claim_launch());
    let expires = Instant::now() + Duration::from_secs(15);
    let (_peer, stream) = UnixStream::pair().unwrap();
    assert!(Service::launch(0, expires, stream).is_err());
    let (_peer, stream) = UnixStream::pair().unwrap();
    assert!(Service::launch(7, Instant::now(), stream).is_err());
}

#[test]
fn losing_the_launch_stream_or_closing_its_file_ends_the_request() {
    for clunk in [false, true] {
        for claimed in [false, true] {
            let mut t = launcher();
            t.call(0, &write(&ONE), 0);
            assert!(!claimed || t.owner.claim_launch());
            if clunk {
                t.peers[0]
                    .write_all(&frame(120, &1u32.to_le_bytes()))
                    .unwrap();
            } else {
                t.peers[0].shutdown(std::net::Shutdown::Both).unwrap();
            }
            assert!(t.ended(), "clunk {clunk} claimed {claimed}");
            assert!(!t.owner.claim_launch());
            assert!(t.owner.finish_launch(LaunchOutcome::Started).is_err());
        }
    }
}
