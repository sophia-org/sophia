//! A scripted peer stands in for an admitted root. No Session launch is implied.
use sophia_9p_client::{
    pipeline::{IoBudget, Pipeline, PipelineLimits, Reply},
    records::Errno,
};
use sophia_application_client::{Client, Error, File, Operation, ResultData as Done};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(3);
const WINDOW: u64 = 0xab;
const EVENTS: File = File::Events(WINDOW);

struct Peer {
    stream: UnixStream,
    tag: [u8; 2],
}
impl Peer {
    fn request(&mut self, kind: u8) -> Vec<u8> {
        let mut h = [0; 7];
        self.stream.read_exact(&mut h).unwrap();
        assert_eq!(kind, h[4]);
        self.tag.copy_from_slice(&h[5..]);
        let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
        assert!((7..=65536).contains(&n));
        let mut b = vec![0; n - 7];
        self.stream.read_exact(&mut b).unwrap();
        b
    }
    fn reply(&mut self, kind: u8, b: &[u8]) {
        let mut packet = ((7 + b.len()) as u32).to_le_bytes().to_vec();
        packet.push(kind);
        packet.extend(self.tag);
        packet.extend(b);
        self.stream.write_all(&packet).unwrap();
    }
    fn pair() -> (Client, Self) {
        let (local, remote) = UnixStream::pair().unwrap();
        remote.set_read_timeout(Some(LIMIT)).unwrap();
        let initial = thread::spawn(move || {
            let mut p = Peer {
                stream: remote,
                tag: [0; 2],
            };
            let version = p.request(100);
            p.reply(101, &version);
            p.request(104);
            let mut qid = [0; 13];
            qid[0] = 128;
            p.reply(105, &qid);
            p
        });
        let mut pipe = Pipeline::over(local, PipelineLimits::default(), LIMIT).unwrap();
        let (tag, root) = pipe.attach(b"fixture", b"application").unwrap();
        assert!(matches!(
            pipe.wait(tag, Instant::now() + LIMIT),
            Ok(Reply::Attach(_))
        ));
        (
            Client::admitted(pipe, root).unwrap(),
            initial.join().unwrap(),
        )
    }
    fn take(&mut self, c: &mut Client, kind: u8) -> Vec<u8> {
        c.poll(&mut IoBudget::new(4096)).unwrap();
        self.request(kind)
    }
    fn done(c: &mut Client) -> Result<(File, Done), Error> {
        let deadline = Instant::now() + LIMIT;
        loop {
            c.poll(&mut IoBudget::new(4096))?;
            if let Some(done) = c.take()? {
                return Ok(done);
            }
            assert!(Instant::now() < deadline);
            c.wait_for_io(Duration::from_millis(10))?;
        }
    }
    fn open(&mut self, c: &mut Client, file: File, names: &[&str], flags: u32) {
        c.open(file).unwrap();
        let walk = self.take(c, 110);
        let mut expected = (names.len() as u16).to_le_bytes().to_vec();
        let mut qids = expected.clone();
        for (i, name) in names.iter().enumerate() {
            expected.extend((name.len() as u16).to_le_bytes());
            expected.extend(name.as_bytes());
            qids.push(if i + 1 == names.len() { 0 } else { 128 });
            qids.extend([0; 12]);
        }
        assert_eq!(walk[8..], expected);
        self.reply(111, &qids);
        c.poll(&mut IoBudget::new(4096)).unwrap();
        assert_eq!(c.take(), Ok(None));
        let open = self.take(c, 12);
        assert_eq!(open[4..], flags.to_le_bytes());
        self.reply(13, &[0; 17]);
        assert_eq!(Self::done(c), Ok((file, Done::Opened)));
    }
    fn written(&mut self, c: &mut Client, file: File) -> Vec<u8> {
        let b = self.take(c, 118);
        assert_eq!(&b[4..12], &[0; 8]);
        assert_eq!(b[12..16], ((b.len() - 16) as u32).to_le_bytes());
        self.reply(119, &b[12..16]);
        assert_eq!(Self::done(c), Ok((file, Done::Written)));
        b[16..].to_vec()
    }
    fn data(&mut self, c: &mut Client, offset: u64, data: &[u8]) {
        let b = self.take(c, 116);
        assert_eq!(b[4..12], offset.to_le_bytes());
        let mut r = (data.len() as u32).to_le_bytes().to_vec();
        r.extend(data);
        self.reply(117, &r);
    }
    fn record(&mut self, c: &mut Client, file: File, r: &[u8]) {
        c.read(file).unwrap();
        self.data(c, 0, r);
        let (got, Done::Record(value)) = Self::done(c).unwrap() else {
            panic!()
        };
        assert_eq!(got, file);
        assert_eq!(value.encode().unwrap(), r);
    }
}
fn message(kind: u8, serial: u8) -> [u8; 48] {
    let mut b = [0; 48];
    b[..4].copy_from_slice(b"SAW1");
    b[4] = kind;
    b[8] = serial;
    b
}

#[test]
fn lifecycle_and_independent_streams() {
    let (mut c, mut p) = Peer::pair();
    p.open(&mut c, File::Main, &["app-v1"], 2);
    c.create(1, 540, 352).unwrap();
    let mut create = message(1, 1);
    create[16..20].copy_from_slice(&540_u32.to_le_bytes());
    create[20..24].copy_from_slice(&352_u32.to_le_bytes());
    assert_eq!(p.written(&mut c, File::Main), create);
    assert_eq!(c.create(2, 0, 0), Err(Error::Busy));
    let mut refused = message(3, 1);
    refused[16] = 1;
    refused[24] = 4;
    p.record(&mut c, File::Main, &refused);
    assert_eq!(c.create(1, 0, 0), Err(Error::Invalid));
    c.create(2, 0, 0).unwrap();
    p.written(&mut c, File::Main);
    let mut prior = message(5, 2);
    prior[16..32].copy_from_slice(b"0000000000000031");
    prior[32] = 2;
    p.record(&mut c, File::Main, &prior);
    assert_eq!(c.create(3, 0, 0), Err(Error::Busy));
    let mut created = message(2, 3);
    created[16] = 2;
    created[24..40].copy_from_slice(b"00000000000000ab");
    p.record(&mut c, File::Main, &created);
    p.open(
        &mut c,
        EVENTS,
        &["windows", "00000000000000ab", "events"],
        2,
    );
    p.open(
        &mut c,
        File::Label(WINDOW),
        &["windows", "00000000000000ab", "label"],
        1,
    );
    for depth in [1, 2] {
        for missing in [File::Events(0x31), File::Label(0x31)] {
            send_prefix(&mut c, &mut p, missing, depth, true);
            assert_eq!(
                Peer::done(&mut c),
                Ok((missing, Done::PartialWalk { walked: depth }))
            );
            assert_eq!(c.clunk(missing), Err(Error::Invalid));
            assert!(!c.io_interest().unwrap().writable);
        }
    }
    p.open(&mut c, File::Keymap, &["keymap"], 0);
    for text in ["\n", "\u{85}", "\0", &"x".repeat(129)] {
        assert_eq!(c.label(WINDOW, "demo", text), Err(Error::Invalid));
    }
    c.label(WINDOW, "demo", "DEMO").unwrap();
    assert_eq!(p.written(&mut c, File::Label(WINDOW)), b"demo\nDEMO");
    c.label(WINDOW, "", "").unwrap();
    assert!(p.written(&mut c, File::Label(WINDOW)).is_empty());
    c.pin().unwrap();
    p.data(&mut c, 0, &[9, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        Peer::done(&mut c),
        Ok((
            File::Keymap,
            Done::Pinned {
                generation: 9,
                length: 3
            }
        ))
    );
    assert_eq!(c.chunk(8, 0), Err(Error::Invalid));
    c.chunk(9, 1).unwrap();
    p.data(&mut c, (9 << 32) | 1, b"ap");
    assert_eq!(
        Peer::done(&mut c),
        Ok((
            File::Keymap,
            Done::Chunk {
                generation: 9,
                data: b"ap".to_vec()
            }
        ))
    );
    let mut configure = message(1, 1);
    configure[32] = 12;
    configure[36] = 6;
    configure[40] = 120;
    p.record(&mut c, EVENTS, &configure);
    assert_eq!(c.read(EVENTS), Err(Error::Busy));
    assert_eq!(c.ack(WINDOW, 2), Err(Error::Invalid));
    c.ack(WINDOW, 1).unwrap();
    assert_eq!(p.written(&mut c, EVENTS), message(8, 1));
    let mut motion = message(4, 2);
    motion[16] = 10;
    motion[32] = 16;
    motion[34] = 3;
    p.record(&mut c, EVENTS, &motion);
    assert_eq!(c.ack(WINDOW, 2), Err(Error::Invalid));
    // A waiting answer read must not prevent Retire.
    c.read(File::Main).unwrap();
    p.take(&mut c, 116);
    let tag = p.tag;
    c.retire(WINDOW).unwrap();
    let mut retire = message(4, 0);
    retire[16..32].copy_from_slice(b"00000000000000ab");
    assert_eq!(p.written(&mut c, File::Main), retire);
    p.tag = tag;
    let mut retired = message(5, 4);
    retired[16..32].copy_from_slice(&retire[16..32]);
    retired[32] = 1;
    p.reply(117, &[&48_u32.to_le_bytes()[..], &retired].concat());
    assert!(matches!(
        Peer::done(&mut c),
        Ok((File::Main, Done::Record(_)))
    ));
    let mut end = message(7, 3);
    end[32] = 1;
    p.record(&mut c, EVENTS, &end);
    assert_eq!(c.read(EVENTS), Err(Error::Invalid));
    c.clunk(EVENTS).unwrap();
    p.take(&mut c, 120);
    p.reply(121, &[]);
    assert_eq!(Peer::done(&mut c), Ok((EVENTS, Done::Closed)));
    c.read(File::Main).unwrap();
    c.cancel();
    let (mut c, mut p) = Peer::pair();
    assert_eq!(c.ack(WINDOW, 1), Err(Error::Invalid));
    assert_eq!(c.chunk(9, 0), Err(Error::Invalid));
    p.open(&mut c, File::Main, &["app-v1"], 2);
    c.create(1, 0, 0).unwrap();
    p.take(&mut c, 118);
    p.reply(7, &11_u32.to_le_bytes());
    assert_eq!(
        Peer::done(&mut c),
        Ok((File::Main, Done::Refused(Operation::Write, Errno(11))))
    );
    c.create(2, 0, 0).unwrap();
    p.written(&mut c, File::Main);
    c.read(File::Main).unwrap();
    p.data(&mut c, 0, &refused);
    assert_eq!(Peer::done(&mut c), Err(Error::BadReply));
    assert_eq!(c.take(), Err(Error::BadReply));
}

fn send_prefix(c: &mut Client, p: &mut Peer, file: File, depth: usize, valid: bool) {
    c.open(file).unwrap();
    let walk = p.take(c, 110);
    assert_eq!(&walk[21..37], b"0000000000000031");
    let mut body = (depth as u16).to_le_bytes().to_vec();
    for i in 0..depth {
        body.push(if i + 1 == depth && !valid { 0 } else { 128 });
        body.extend([0; 12]);
    }
    p.reply(111, &body);
}

#[test]
fn a_regular_file_cannot_be_a_directory_prefix() {
    for depth in [1, 2] {
        let (mut c, mut p) = Peer::pair();
        send_prefix(&mut c, &mut p, File::Events(0x31), depth, false);
        assert_eq!(Peer::done(&mut c), Err(Error::BadReply));
        assert_eq!(c.take(), Err(Error::BadReply));
    }
}

fn pixel_row(key: &str) -> Vec<u8> {
    let (_, hex) = include_str!("first-frame.tsv")
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .find(|(name, _)| *name == key)
        .unwrap();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn pixel_files_share_the_role_and_support_a_waiting_read() {
    let (mut c, mut p) = Peer::pair();
    let channel = File::PixelChannel;
    let ring = File::PixelRing(0xa1);
    let frames = File::Frames(0xa1);
    assert_eq!(c.open(File::Frames(0)), Err(Error::Invalid));
    p.open(&mut c, channel, &["pixel-channel-v1"], 0);
    p.open(
        &mut c,
        ring,
        &["windows", "00000000000000a1", "pixel-ring-v1"],
        2,
    );
    p.open(
        &mut c,
        frames,
        &["windows", "00000000000000a1", "frames"],
        2,
    );
    let read = |p: &mut Peer, c: &mut Client, file, key: &str| {
        c.read(file).unwrap();
        let data = pixel_row(key);
        p.data(c, 0, &data);
        assert_eq!(Peer::done(c), Ok((file, Done::Pixel(data))));
    };
    read(&mut p, &mut c, channel, "settings");
    read(&mut p, &mut c, channel, "ready");
    assert_eq!(
        c.write_pixel(channel, &pixel_row("settings")),
        Err(Error::Invalid)
    );
    let mut wrong = pixel_row("request");
    wrong[48] ^= 1;
    assert_eq!(c.write_pixel(ring, &wrong), Err(Error::Invalid));
    for (write, reply) in [("request", "granted"), ("mapped", "ringready")] {
        let record = pixel_row(write);
        c.write_pixel(ring, &record).unwrap();
        assert_eq!(p.written(&mut c, ring), record);
        read(&mut p, &mut c, ring, reply);
    }
    assert_eq!(
        c.write_pixel(frames, &pixel_row("accepted")),
        Err(Error::Invalid)
    );
    assert_eq!(
        c.write_pixel(frames, &pixel_row("offer")[..79]),
        Err(Error::Invalid)
    );
    c.read(frames).unwrap();
    let request = p.take(&mut c, 116);
    assert_eq!(request[4..12], [0; 8]);
    assert_eq!(request[12..], 80u32.to_le_bytes());
    let tag = p.tag;
    let offer = pixel_row("offer");
    c.write_pixel(frames, &offer).unwrap();
    assert_eq!(p.written(&mut c, frames), offer);
    p.tag = tag;
    let bytes = pixel_row("accepted");
    let mut answer = 80u32.to_le_bytes().to_vec();
    answer.extend(&bytes);
    p.reply(117, &answer);
    assert_eq!(Peer::done(&mut c), Ok((frames, Done::Pixel(bytes))));
    read(&mut p, &mut c, frames, "released");
    read(&mut p, &mut c, frames, "presented");
    c.read(frames).unwrap();
    p.data(&mut c, 0, &offer);
    assert_eq!(Peer::done(&mut c), Err(Error::BadReply));
}

fn read_channel(p: &mut Peer, c: &mut Client, key: &str) {
    c.read(File::PixelChannel).unwrap();
    let data = pixel_row(key);
    p.data(c, 0, &data);
    assert_eq!(Peer::done(c), Ok((File::PixelChannel, Done::Pixel(data))));
}

#[test]
fn v2_is_explicit_waits_for_ready_and_ends_at_closed() {
    let (mut c, mut p) = Peer::pair();
    c.accept_stall_and_session_loss_v2().unwrap();
    assert_eq!(c.accept_stall_and_session_loss_v2(), Err(Error::Invalid));
    p.open(&mut c, File::Main, &["app-v1"], 2);
    let ring = File::PixelRing(0xa1);
    let frames = File::Frames(0xa1);
    let channel = File::PixelChannel;
    assert_eq!(c.create(1, 540, 352), Err(Error::Invalid));
    p.open(&mut c, channel, &["pixel-channel-v2"], 0);
    read_channel(&mut p, &mut c, "settings");
    assert_eq!(c.create(1, 540, 352), Err(Error::Invalid));
    assert_eq!(c.open(ring), Err(Error::Invalid));
    assert_eq!(c.open(frames), Err(Error::Invalid));
    read_channel(&mut p, &mut c, "ready");
    c.create(1, 540, 352).unwrap();
    let create = p.written(&mut c, File::Main);
    assert_eq!(&create[..4], b"SAW1");
    let mut created = message(2, 1);
    created[16] = 1;
    created[24..40].copy_from_slice(b"00000000000000a1");
    p.record(&mut c, File::Main, &created);
    p.open(
        &mut c,
        ring,
        &["windows", "00000000000000a1", "pixel-ring-v2"],
        2,
    );
    p.open(
        &mut c,
        frames,
        &["windows", "00000000000000a1", "frames"],
        2,
    );
    for (write, read) in [("request", "granted"), ("mapped", "ringready")] {
        let mut data = pixel_row(write);
        assert_eq!(c.write_pixel(ring, &data), Err(Error::Invalid));
        data[7] = b'2';
        if write == "request" {
            data[48] ^= 1;
            assert_eq!(c.write_pixel(ring, &data), Err(Error::Invalid));
            data[48] ^= 1;
        }
        c.write_pixel(ring, &data).unwrap();
        assert_eq!(p.written(&mut c, ring), data);
        let mut answer = pixel_row(read);
        answer[7] = b'2';
        if read == "granted" {
            answer[96..104].fill(0);
        }
        c.read(ring).unwrap();
        p.data(&mut c, 0, &answer);
        assert_eq!(Peer::done(&mut c), Ok((ring, Done::Pixel(answer))));
    }
    let offer = pixel_row("offer");
    c.write_pixel(frames, &offer).unwrap();
    assert_eq!(p.written(&mut c, frames), offer);
    for r in ["accepted", "released", "presented"] {
        let data = pixel_row(r);
        c.read(frames).unwrap();
        p.data(&mut c, 0, &data);
        assert_eq!(Peer::done(&mut c), Ok((frames, Done::Pixel(data))));
    }
    let mut closed = pixel_row("ready");
    closed[4] = 3;
    closed[8] += 1;
    closed[24] = 1;
    c.read(channel).unwrap();
    p.data(&mut c, 0, &closed);
    assert_eq!(Peer::done(&mut c), Ok((channel, Done::Pixel(closed))));
    assert_eq!(c.create(2, 540, 352), Err(Error::Invalid));
    assert_eq!(c.write_pixel(frames, &offer), Err(Error::Invalid));
    c.retire(0xa1).unwrap();
    p.written(&mut c, File::Main);
}

#[test]
fn version_is_fixed_even_if_the_first_pixel_walk_fails() {
    for v2 in [true, false] {
        let (mut c, mut p) = Peer::pair();
        if v2 {
            c.accept_stall_and_session_loss_v2().unwrap();
        }
        c.open(File::PixelChannel).unwrap();
        let walk = p.take(&mut c, 110);
        assert_eq!(
            &walk[12..],
            if v2 {
                b"pixel-channel-v2"
            } else {
                b"pixel-channel-v1"
            }
        );
        p.reply(7, &2u32.to_le_bytes());
        assert_eq!(
            Peer::done(&mut c),
            Ok((File::PixelChannel, Done::Refused(Operation::Walk, Errno(2))))
        );
        assert_eq!(c.accept_stall_and_session_loss_v2(), Err(Error::Invalid));
        if v2 {
            assert_eq!(c.open(File::PixelChannel), Err(Error::Invalid));
        }
        p.open(&mut c, File::Main, &["app-v1"], 2);
    }
}

#[test]
fn wrong_generation_or_other_ring_version_fails_the_connection() {
    for (v2, wrong_generation) in [(true, true), (true, false), (false, false)] {
        let (mut c, mut p) = Peer::pair();
        if v2 {
            c.accept_stall_and_session_loss_v2().unwrap();
        }
        p.open(
            &mut c,
            File::PixelChannel,
            &[if v2 {
                "pixel-channel-v2"
            } else {
                "pixel-channel-v1"
            }],
            0,
        );
        read_channel(&mut p, &mut c, "settings");
        if wrong_generation {
            let mut answer = pixel_row("ready");
            answer[16] ^= 1;
            c.read(File::PixelChannel).unwrap();
            p.data(&mut c, 0, &answer);
        } else {
            read_channel(&mut p, &mut c, "ready");
            let ring = File::PixelRing(0xa1);
            p.open(
                &mut c,
                ring,
                &[
                    "windows",
                    "00000000000000a1",
                    if v2 { "pixel-ring-v2" } else { "pixel-ring-v1" },
                ],
                2,
            );
            let mut grant = pixel_row("granted");
            if !v2 {
                grant[7] = b'2';
            }
            c.read(ring).unwrap();
            p.data(&mut c, 0, &grant);
        }
        assert_eq!(Peer::done(&mut c), Err(Error::BadReply));
        assert_eq!(c.take(), Err(Error::BadReply));
    }
}

#[test]
fn clunk_ends_v2_before_the_reply_and_a_new_connection_starts_in_v1() {
    let (mut c, mut p) = Peer::pair();
    c.accept_stall_and_session_loss_v2().unwrap();
    let channel = File::PixelChannel;
    p.open(&mut c, File::Main, &["app-v1"], 2);
    p.open(&mut c, channel, &["pixel-channel-v2"], 0);
    read_channel(&mut p, &mut c, "settings");
    read_channel(&mut p, &mut c, "ready");
    c.clunk(channel).unwrap();
    assert_eq!(c.create(1, 540, 352), Err(Error::Invalid));
    p.take(&mut c, 120);
    p.reply(121, &[]);
    assert_eq!(Peer::done(&mut c), Ok((channel, Done::Closed)));
    assert_eq!(c.open(channel), Err(Error::Invalid));
    c.cancel();
    let (mut c, mut p) = Peer::pair();
    p.open(&mut c, channel, &["pixel-channel-v1"], 0);
}

#[cfg(feature = "experimental-pixel-pull")]
#[test]
fn pull_is_one_selection_and_never_exposes_rings_or_frames() {
    let (mut c, mut p) = Peer::pair();
    c.select_pull().unwrap();
    assert_eq!(c.select_pull(), Err(Error::Invalid));
    assert_eq!(c.accept_stall_and_session_loss_v2(), Err(Error::Invalid));
    p.open(&mut c, File::Main, &["app-v1"], 2);
    assert_eq!(c.create(1, 540, 352), Err(Error::Invalid));
    p.open(&mut c, File::PixelChannel, &["pixel-channel-pull-v1"], 0);
    read_channel(&mut p, &mut c, "settings");
    assert_eq!(c.create(1, 540, 352), Err(Error::Invalid));
    read_channel(&mut p, &mut c, "ready");
    assert_eq!(c.open(File::Frames(1)), Err(Error::Invalid));
    assert_eq!(c.open(File::PixelRing(1)), Err(Error::Invalid));
    assert_eq!(c.open(File::PixelPull(1)), Err(Error::Invalid));
    assert_eq!(c.clunk(File::PixelChannel), Err(Error::Invalid));
    let (mut c, mut p) = Peer::pair();
    p.open(&mut c, File::PixelChannel, &["pixel-channel-v1"], 0);
    assert_eq!(c.select_pull(), Err(Error::Invalid));
}
