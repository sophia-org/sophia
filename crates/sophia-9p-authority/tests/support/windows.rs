//! The window export behind the real 9P core, in memory: no socket, no
//! listener, no device, so it runs on every host. Requests are framed here
//! from the 9P2000.L specification.
use super::*;
use sophia_9p::{Connection, Limits};
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile,
};

#[cfg(unix)]
#[path = "window_colour.rs"]
mod colour;
#[path = "window_configures.rs"]
mod configures;
#[path = "window_input.rs"]
mod input;
#[cfg(unix)]
#[path = "window_inputs.rs"]
mod inputs;
#[path = "window_login.rs"]
mod login;
#[path = "window_pixels.rs"]
mod pixels;
#[cfg(unix)]
#[path = "window_port.rs"]
mod port;
#[path = "window_seat.rs"]
mod seat;

const ENOENT: u32 = 2;
const EAGAIN: u32 = 11;
const EACCES: u32 = 13;
const BUSY: u32 = 16;
const EINVAL: u32 = 22;
const ESTALE: u32 = 116;
const APP_FID: u32 = 1;

fn admission(client: u64) -> ClientAdmissionContext {
    ClientAdmissionContext::new(
        ClientAdmissionId::from_raw(client),
        NamespaceContext::new(
            NamespaceId::from_raw(3),
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE,
        )
        .unwrap(),
        ClientAuthProvenance::new(ClientAuthenticationMethod::PeerCredentials, 1).unwrap(),
    )
    .unwrap()
}

struct Peer {
    id: ConnectionId,
    wire: Connection<WindowExport>,
}

type Answer = Result<Vec<u8>, u32>;

impl Peer {
    /// Negotiated and attached at fid 0, with `app-v1` open at fid 1.
    fn new(export: &mut WindowExport, id: u64, images: ImagePath) -> Self {
        let id = ConnectionId(id);
        export.admit(id, admission(id.0), images).unwrap();
        let mut peer = Self {
            id,
            wire: Connection::new(id, None, Limits::default()),
        };
        let mut version = 8192u32.to_le_bytes().to_vec();
        version.extend(8u16.to_le_bytes());
        version.extend(b"9P2000.L");
        peer.ask(export, 100, &version).unwrap();
        peer.attach(export).unwrap();
        peer.open(export, APP_FID, &[b"app-v1"]).unwrap();
        peer
    }

    fn attach(&mut self, export: &mut WindowExport) -> Answer {
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend(u32::MAX.to_le_bytes());
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        self.ask(export, 104, &body)
    }

    fn send(&mut self, export: &mut WindowExport, tag: u16, kind: u8, body: &[u8]) {
        let mut frame = (7 + body.len() as u32).to_le_bytes().to_vec();
        frame.push(kind);
        frame.extend(tag.to_le_bytes());
        frame.extend(body);
        assert_eq!(self.wire.receive(export, &frame).unwrap(), frame.len());
    }

    /// The replies written since the last call: tag, then body or error.
    fn replies(&mut self, export: &mut WindowExport) -> Vec<(u16, Answer)> {
        self.wire.retry_waiting(export).unwrap();
        let bytes = self.wire.output().to_vec();
        self.wire.sent(bytes.len());
        let mut rest = &bytes[..];
        let mut replies = Vec::new();
        while !rest.is_empty() {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            let tag = u16::from_le_bytes(rest[5..7].try_into().unwrap());
            let body = rest[7..size].to_vec();
            let answer = if rest[4] == 7 {
                Err(u32::from_le_bytes(body[..4].try_into().unwrap()))
            } else {
                Ok(body)
            };
            replies.push((tag, answer));
            rest = &rest[size..];
        }
        replies
    }

    fn ask(&mut self, export: &mut WindowExport, kind: u8, body: &[u8]) -> Answer {
        let tag = if kind == 100 { u16::MAX } else { 1 };
        self.send(export, tag, kind, body);
        let mut replies = self.replies(export);
        assert_eq!(replies.len(), 1, "one reply to request {kind}");
        assert_eq!(replies[0].0, tag);
        replies.remove(0).1
    }

    fn walk(&mut self, export: &mut WindowExport, fid: u32, path: &[&[u8]]) -> Answer {
        self.walk_from(export, 0, fid, path)
    }

    fn walk_from(
        &mut self,
        export: &mut WindowExport,
        from: u32,
        fid: u32,
        path: &[&[u8]],
    ) -> Answer {
        let mut body = from.to_le_bytes().to_vec();
        body.extend(fid.to_le_bytes());
        body.extend((path.len() as u16).to_le_bytes());
        for name in path {
            body.extend((name.len() as u16).to_le_bytes());
            body.extend(*name);
        }
        let reply = self.ask(export, 110, &body)?;
        // A partial walk makes no fid. Treat it as the name that is missing.
        let walked = u16::from_le_bytes(reply[..2].try_into().unwrap());
        if usize::from(walked) == path.len() {
            Ok(reply)
        } else {
            Err(ENOENT)
        }
    }

    fn lopen(&mut self, export: &mut WindowExport, fid: u32, flags: u32) -> Answer {
        let body = [fid.to_le_bytes(), flags.to_le_bytes()].concat();
        self.ask(export, 12, &body)
    }

    fn open(&mut self, export: &mut WindowExport, fid: u32, path: &[&[u8]]) -> Answer {
        self.walk(export, fid, path)?;
        self.lopen(export, fid, 2)
    }

    fn events(&mut self, export: &mut WindowExport, fid: u32, name: WindowName) -> Answer {
        self.open(export, fid, &[b"windows", name.as_bytes(), b"events"])
    }

    fn write(&mut self, export: &mut WindowExport, fid: u32, data: &[u8]) -> Result<(), u32> {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend((data.len() as u32).to_le_bytes());
        body.extend(data);
        self.ask(export, 118, &body).map(|_| ())
    }

    fn read_body(fid: u32) -> Vec<u8> {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend(4096u32.to_le_bytes());
        body
    }

    fn read(&mut self, export: &mut WindowExport, fid: u32) -> Answer {
        let reply = self.ask(export, 116, &Self::read_body(fid))?;
        Ok(reply[4..].to_vec())
    }

    /// Whether a read of `fid` waits. The read is flushed again.
    fn waits(&mut self, export: &mut WindowExport, fid: u32) -> bool {
        self.send(export, 9, 116, &Self::read_body(fid));
        let waits = self.replies(export).is_empty();
        if waits {
            self.ask(export, 108, &9u16.to_le_bytes()).unwrap();
        }
        waits
    }

    fn clunk(&mut self, export: &mut WindowExport, fid: u32) {
        self.ask(export, 120, &fid.to_le_bytes()).unwrap();
    }

    fn create(&mut self, export: &mut WindowExport, request: u64) -> Result<(), u32> {
        let create = AppRequest::Create {
            request,
            width: 0,
            height: 0,
        };
        self.write(export, APP_FID, &create.encode().unwrap())
    }

    fn retire(&mut self, export: &mut WindowExport, window: WindowName) -> Result<(), u32> {
        let retire = AppRequest::Retire { window };
        self.write(export, APP_FID, &retire.encode().unwrap())
    }

    fn reply(&mut self, export: &mut WindowExport) -> AppReply {
        AppReply::decode(&self.read(export, APP_FID).unwrap()).unwrap()
    }

    fn event(&mut self, export: &mut WindowExport, fid: u32) -> WindowEvent {
        WindowEvent::decode(&self.read(export, fid).unwrap()).unwrap()
    }

    fn ack(&mut self, export: &mut WindowExport, fid: u32, serial: u64) -> Result<(), u32> {
        self.write(export, fid, &WindowAck { serial }.encode().unwrap())
    }

    fn window(&mut self, export: &mut WindowExport, request: u64) -> WindowName {
        self.create(export, request).unwrap();
        match self.reply(export) {
            AppReply::Created {
                request: named,
                window,
                ..
            } if named == request => window,
            other => panic!("{other:?}"),
        }
    }

    /// Opens `events` of a window, gives it its first size and answers that.
    fn sized(&mut self, export: &mut WindowExport, fid: u32, name: WindowName) {
        self.events(export, fid, name).unwrap();
        assert!(export.configure(self.id, name, (640, 480), 120));
        let first = self.event(export, fid);
        assert!(matches!(first, WindowEvent::Configure { serial: 1, .. }));
        self.ack(export, fid, 1).unwrap();
    }

    /// The names that `windows/` lists.
    fn listed(&mut self, export: &mut WindowExport) -> Vec<Vec<u8>> {
        self.walk(export, 90, &[b"windows"]).unwrap();
        self.lopen(export, 90, 0o200000).unwrap();
        let reply = self.ask(export, 40, &Self::read_body(90)).unwrap();
        self.clunk(export, 90);
        let (mut rest, mut names) = (&reply[4..], Vec::new());
        while !rest.is_empty() {
            // qid[13] offset[8] type[1] name[s]
            let length = usize::from(u16::from_le_bytes(rest[22..24].try_into().unwrap()));
            names.push(rest[24..24 + length].to_vec());
            rest = &rest[24 + length..];
        }
        names
    }
}

fn producer() -> (WindowExport, Peer) {
    let mut export = WindowExport::new();
    let peer = Peer::new(&mut export, 1, ImagePath::TestProducer);
    (export, peer)
}

fn width(event: WindowEvent) -> (u64, u32) {
    match event {
        WindowEvent::Configure { serial, width, .. } => (serial, width),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_host_without_a_pixel_path_refuses_every_window_and_names_no_image_file() {
    for (images, expected) in [
        (ImagePath::Unproved, CreateRefusal::NoPixelPath),
        (ImagePath::NotGranted, CreateRefusal::NotPermitted),
    ] {
        let mut export = WindowExport::new();
        let mut peer = Peer::new(&mut export, 1, images);
        for request in [1, 7] {
            peer.create(&mut export, request).unwrap();
            assert_eq!(
                peer.reply(&mut export),
                AppReply::Refused {
                    serial: if request == 1 { 1 } else { 2 },
                    request,
                    cause: expected
                }
            );
        }
        assert!(peer.listed(&mut export).is_empty());
        assert_eq!(
            peer.walk(&mut export, 5, &[b"pixel-channel-v1"]),
            Err(ENOENT)
        );
    }
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    for file in [&b"frames"[..], b"pixel-ring-v1"] {
        let path = [b"windows", &name.as_bytes()[..], file];
        assert_eq!(peer.walk(&mut export, 5, &path), Err(ENOENT));
    }
}

#[test]
fn a_create_is_outstanding_until_its_answer_is_read() {
    let mut export = WindowExport::new();
    let mut peer = Peer::new(&mut export, 1, ImagePath::Unproved);
    // Malformed and stale numbers spend nothing.
    assert_eq!(peer.write(&mut export, APP_FID, &[0; 48]), Err(EINVAL));
    peer.create(&mut export, 5).unwrap();
    assert_eq!(peer.create(&mut export, 5), Err(EINVAL));
    assert_eq!(peer.create(&mut export, 6), Err(EAGAIN));
    // Reopening the file neither loses the answer nor clears the Create.
    peer.clunk(&mut export, APP_FID);
    peer.open(&mut export, APP_FID, &[b"app-v1"]).unwrap();
    assert_eq!(peer.create(&mut export, 6), Err(EAGAIN));
    assert!(matches!(
        peer.reply(&mut export),
        AppReply::Refused { request: 5, .. }
    ));
    assert!(peer.waits(&mut export, APP_FID), "answered once");
    // The refused number was not spent.
    peer.create(&mut export, 6).unwrap();
    assert!(matches!(
        peer.reply(&mut export),
        AppReply::Refused { request: 6, .. }
    ));
}

#[test]
fn a_flushed_read_spends_no_answer() {
    let (mut export, mut peer) = producer();
    assert!(peer.waits(&mut export, APP_FID));
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    assert!(peer.waits(&mut export, 2));
    export.configure(peer.id, name, (10, 10), 120);
    assert_eq!(width(peer.event(&mut export, 2)), (1, 10));
}

fn places_are_held_until_retired_is_read(open: bool) {
    let (mut export, mut peer) = producer();
    let names: Vec<_> = (1..=MAX_WINDOWS as u64)
        .map(|request| {
            let name = peer.window(&mut export, request);
            if open {
                let fid = 100 + request as u32;
                peer.events(&mut export, fid, name).unwrap();
            }
            name
        })
        .collect();
    for name in &names {
        peer.retire(&mut export, *name).unwrap();
    }
    assert!(peer.listed(&mut export).is_empty());
    // An End is kept only for a file that can still read it.
    let ends = if open { MAX_WINDOWS } else { 0 };
    assert_eq!(export.clients[&peer.id].ended.len(), ends);
    // The 32 places are still taken, and the refusal has a place of its own.
    peer.create(&mut export, 33).unwrap();
    assert_eq!(peer.create(&mut export, 34), Err(EAGAIN));
    let retired = |reply| match reply {
        AppReply::Retired { window, cause, .. } => (window, cause),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        retired(peer.reply(&mut export)),
        (names[0], WindowEnd::Requested)
    );
    assert_eq!(peer.create(&mut export, 34), Err(EAGAIN));
    for name in &names[1..] {
        assert_eq!(retired(peer.reply(&mut export)).0, *name);
    }
    assert!(matches!(
        peer.reply(&mut export),
        AppReply::Refused {
            request: 33,
            cause: CreateRefusal::WindowLimit,
            ..
        }
    ));
    let again = peer.window(&mut export, 34);
    assert!(!names.contains(&again), "a name is never reused");
}

#[test]
fn thirty_two_unread_closures_hold_their_places() {
    places_are_held_until_retired_is_read(false);
}

#[test]
fn thirty_two_unread_closures_hold_their_places_with_events_open() {
    places_are_held_until_retired_is_read(true);
}

#[test]
fn one_read_retired_frees_one_place() {
    let (mut export, mut peer) = producer();
    let names: Vec<_> = (1..=32).map(|n| peer.window(&mut export, n)).collect();
    peer.retire(&mut export, names[3]).unwrap();
    peer.reply(&mut export);
    peer.window(&mut export, 33);
    peer.create(&mut export, 34).unwrap();
    assert!(matches!(peer.reply(&mut export), AppReply::Refused { .. }));
}

#[test]
fn created_comes_before_retired_when_the_window_ends_at_once() {
    let (mut export, mut peer) = producer();
    peer.create(&mut export, 1).unwrap();
    let name = WindowName::parse(&peer.listed(&mut export)[0]).unwrap();
    assert!(export.end_window(peer.id, name, WindowEnd::Policy));
    assert!(!export.end_window(peer.id, name, WindowEnd::Policy), "once");
    assert_eq!(
        [peer.reply(&mut export), peer.reply(&mut export)],
        [
            AppReply::Created {
                serial: 1,
                request: 1,
                window: name
            },
            AppReply::Retired {
                serial: 2,
                window: name,
                cause: WindowEnd::Policy
            },
        ]
    );
    assert!(peer.waits(&mut export, APP_FID));
}

#[test]
fn an_unsent_size_is_replaced_where_it_stands_and_has_no_serial() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    assert!(export.configure(peer.id, name, (10, 10), 120));
    assert!(export.request_close(peer.id, name));
    assert!(export.request_close(peer.id, name));
    assert!(export.configure(peer.id, name, (20, 10), 120));
    assert!(!export.configure(peer.id, name, (0, 10), 120));
    // The newer size keeps the first place and takes the first serial.
    assert_eq!(width(peer.event(&mut export, 2)), (1, 20));
    // It was sent, so a newer one waits behind the close and changes nothing.
    assert!(export.configure(peer.id, name, (30, 10), 120));
    assert_eq!(width(peer.event(&mut export, 2)), (1, 20));
    peer.ack(&mut export, 2, 1).unwrap();
    assert!(matches!(
        peer.event(&mut export, 2),
        WindowEvent::CloseRequested { serial: 2, .. }
    ));
    peer.ack(&mut export, 2, 2).unwrap();
    assert_eq!(width(peer.event(&mut export, 2)), (3, 30));
    peer.ack(&mut export, 2, 3).unwrap();
    assert!(peer.waits(&mut export, 2), "one close, and no more");
}

#[test]
fn a_stray_ack_changes_nothing_and_a_missing_one_meets_its_deadline() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    assert_eq!(peer.ack(&mut export, 2, 1), Err(EINVAL), "nothing was sent");
    export.set_time(5_000_000);
    export.configure(peer.id, name, (10, 10), 120);
    export.set_time(9_000_000);
    assert!(!export.overdue(peer.id, name), "unsent is not late");
    let first = peer.event(&mut export, 2);
    assert!(matches!(
        first,
        WindowEvent::Configure {
            time: 9_000_000,
            ..
        }
    ));
    assert_eq!(peer.ack(&mut export, 2, 2), Err(EINVAL));
    export.set_time(9_000_000 + ACK_DEADLINE_MICROS - 1_000);
    assert!(!export.overdue(peer.id, name));
    // Reading it again gives the same record and no more time.
    assert_eq!(peer.event(&mut export, 2), first);
    export.set_time(9_000_000 + ACK_DEADLINE_MICROS);
    assert!(export.overdue(peer.id, name));
    peer.ack(&mut export, 2, 1).unwrap();
    assert!(!export.overdue(peer.id, name));
    assert_eq!(peer.ack(&mut export, 2, 1), Err(EINVAL), "once");
}

#[test]
fn an_open_events_file_reads_end_once_and_then_nothing() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    let path: [&[u8]; 3] = [b"windows", name.as_bytes(), b"events"];
    peer.walk(&mut export, 3, &path).unwrap();
    peer.events(&mut export, 2, name).unwrap();
    assert_eq!(peer.lopen(&mut export, 3, 2), Err(BUSY));
    export.configure(peer.id, name, (10, 10), 120);
    peer.event(&mut export, 2);
    export.configure(peer.id, name, (20, 10), 120);
    export.end_window(peer.id, name, WindowEnd::Policy);
    // Both the unacknowledged and the unsent size are gone.
    assert_eq!(peer.ack(&mut export, 2, 1), Err(ESTALE));
    assert!(matches!(
        peer.event(&mut export, 2),
        WindowEvent::End {
            serial: 2,
            cause: WindowEnd::Policy,
            ..
        }
    ));
    for _ in 0..2 {
        assert_eq!(peer.read(&mut export, 2), Ok(Vec::new()));
    }
    // Walked and not open, and a fresh walk.
    let mut attributes = 3u32.to_le_bytes().to_vec();
    attributes.extend(0x3fffu64.to_le_bytes());
    assert_eq!(peer.ask(&mut export, 24, &attributes), Err(ESTALE));
    assert_eq!(peer.lopen(&mut export, 3, 2), Err(ESTALE));
    assert_eq!(peer.walk(&mut export, 4, &path), Err(ENOENT));
    peer.clunk(&mut export, 2);
    assert!(export.clients[&peer.id].ended.is_empty());
    assert!(matches!(peer.reply(&mut export), AppReply::Retired { .. }));
}

#[test]
fn a_window_that_ends_with_its_first_size_unread_reads_end_and_then_nothing() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    assert!(export.configure(peer.id, name, (10, 10), 120));
    assert!(export.end_window(peer.id, name, WindowEnd::Policy));
    assert!(matches!(
        peer.event(&mut export, 2),
        WindowEvent::End {
            serial: 1,
            cause: WindowEnd::Policy,
            ..
        }
    ));
    for _ in 0..2 {
        assert_eq!(peer.read(&mut export, 2), Ok(Vec::new()));
    }
}

#[test]
fn a_waiting_read_completes_with_end_and_an_unread_end_goes_with_its_file() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    peer.send(&mut export, 7, 116, &Peer::read_body(2));
    assert!(
        peer.replies(&mut export).is_empty(),
        "an idle window is silent"
    );
    export.end_window(peer.id, name, WindowEnd::Budget);
    let replies = peer.replies(&mut export);
    assert_eq!(replies.len(), 1);
    let end = WindowEvent::decode(&replies[0].1.as_ref().unwrap()[4..]).unwrap();
    assert!(matches!(end, WindowEvent::End { serial: 1, .. }));

    let other = peer.window_after_retired(&mut export, 2);
    peer.events(&mut export, 5, other).unwrap();
    export.end_window(peer.id, other, WindowEnd::Budget);
    assert_eq!(export.clients[&peer.id].ended.len(), 2);
    peer.clunk(&mut export, 5);
    assert_eq!(export.clients[&peer.id].ended.len(), 1);
}

impl Peer {
    fn window_after_retired(&mut self, export: &mut WindowExport, request: u64) -> WindowName {
        assert!(matches!(self.reply(export), AppReply::Retired { .. }));
        self.window(export, request)
    }
}

#[test]
fn another_application_sees_and_reaches_nothing() {
    let (mut export, mut peer) = producer();
    let mut stranger = Peer::new(&mut export, 2, ImagePath::TestProducer);
    let name = peer.window(&mut export, 1);
    assert_eq!(peer.listed(&mut export), [name.as_bytes().to_vec()]);
    assert!(stranger.listed(&mut export).is_empty());
    let path: [&[u8]; 2] = [b"windows", name.as_bytes()];
    assert_eq!(stranger.walk(&mut export, 5, &path), Err(ENOENT));
    // The first step of a walk carries the error itself.
    stranger.walk(&mut export, 6, &[b"windows"]).unwrap();
    for absent in [&name.as_bytes()[..], &[b'0'; 16], b"..x", b"A"] {
        let answer = stranger.walk_from(&mut export, 6, 7, &[absent]);
        assert_eq!(answer, Err(ENOENT));
    }
    assert_eq!(stranger.retire(&mut export, name), Err(ENOENT));
    assert!(!export.end_window(stranger.id, name, WindowEnd::Policy));
    let theirs = stranger.window(&mut export, 1);
    assert_ne!(theirs, name);
    assert_eq!(peer.listed(&mut export), [name.as_bytes().to_vec()]);
}

#[test]
fn revocation_leaves_every_fid_stale_and_a_new_admission_starts_empty() {
    let (mut export, mut peer) = producer();
    let name = peer.window(&mut export, 1);
    peer.events(&mut export, 2, name).unwrap();
    peer.send(&mut export, 7, 116, &Peer::read_body(2));
    assert!(export.revoke(peer.id));
    assert_eq!(peer.replies(&mut export), [(7, Err(ESTALE))], "no End");
    assert_eq!(peer.read(&mut export, APP_FID), Err(ESTALE));

    export
        .admit(peer.id, admission(1), ImagePath::TestProducer)
        .unwrap();
    peer.clunk(&mut export, 0);
    peer.attach(&mut export).unwrap();
    peer.open(&mut export, 11, &[b"app-v1"]).unwrap();
    assert_eq!(peer.read(&mut export, 2), Err(ESTALE));
    assert!(peer.listed(&mut export).is_empty());
    // Releasing the old open file does not free the new one.
    peer.clunk(&mut export, APP_FID);
    assert_eq!(peer.open(&mut export, 12, &[b"app-v1"]), Err(BUSY));

    let id = peer.id;
    peer.wire.close(&mut export);
    assert!(!export.clients.contains_key(&id));
}

#[test]
fn files_open_for_reading_and_writing_only_and_take_whole_records() {
    let (mut export, mut peer) = producer();
    peer.walk(&mut export, 5, &[b"app-v1"]).unwrap();
    assert_eq!(peer.lopen(&mut export, 5, 0), Err(EACCES));
    assert_eq!(peer.lopen(&mut export, 5, 2), Err(BUSY));
    peer.create(&mut export, 1).unwrap();
    let mut short = APP_FID.to_le_bytes().to_vec();
    short.extend(0u64.to_le_bytes());
    short.extend(47u32.to_le_bytes());
    assert_eq!(peer.ask(&mut export, 116, &short), Err(EINVAL));
    assert!(matches!(peer.reply(&mut export), AppReply::Created { .. }));
}

#[test]
fn a_name_and_its_number_agree() {
    for raw in [1, 9, 10, 0xabcdef, u64::MAX] {
        assert_eq!(number(WindowName::from_raw(raw).unwrap()), raw);
    }
}

#[test]
fn a_label_is_replaced_whole_and_taken_at_most_once_in_its_interval() {
    let (mut export, mut peer) = producer();
    let (id, name) = (peer.id, peer.window(&mut export, 1));
    let path: [&[u8]; 3] = [b"windows", name.as_bytes(), b"label"];
    peer.walk(&mut export, 5, &path).unwrap();
    assert_eq!(peer.lopen(&mut export, 5, 0), Err(EACCES));
    assert_eq!(peer.lopen(&mut export, 5, 2), Err(EACCES));
    peer.lopen(&mut export, 5, 1).unwrap();
    peer.walk(&mut export, 6, &path).unwrap();
    assert_eq!(peer.lopen(&mut export, 6, 1), Err(BUSY));
    assert_eq!(export.label_due(id, name), None);
    assert_eq!(export.take_label(id, name), None);

    let label = |class: &str, title: &str| {
        Some(Label {
            class: class.into(),
            title: title.into(),
        })
    };
    let longest = [vec![b'c'; 64], vec![b'\n'], vec![b't'; 128]].concat();
    peer.write(&mut export, 5, &longest).unwrap();
    peer.write(&mut export, 5, "term\n\u{e9}dit".as_bytes())
        .unwrap();
    let long_class = [vec![b'c'; 65], vec![b'\n']].concat();
    let long_title = [vec![b'\n'], vec![b't'; 129]].concat();
    for bad in [
        &b"no newline"[..],
        b"a\nb\nc",
        b"a\nb\0",
        b"a\tb\nc",
        b"a\n\xc2\x85",
        b"a\n\xff",
        &long_class,
        &long_title,
    ] {
        assert_eq!(peer.write(&mut export, 5, bad), Err(EINVAL), "{bad:?}");
    }
    // The latest good one alone, and the refused ones changed nothing.
    export.set_time(1_000_000);
    assert_eq!(export.take_label(id, name), label("term", "\u{e9}dit"));
    assert_eq!(export.take_label(id, name), None);
    peer.write(&mut export, 5, b"x\ny").unwrap();
    peer.write(&mut export, 5, b"").unwrap();
    let due = 1_000_000 + LABEL_INTERVAL_MICROS;
    assert_eq!(export.label_due(id, name), Some(due));
    export.set_time(due - 1);
    assert_eq!(export.take_label(id, name), None);
    export.set_time(due);
    assert_eq!(export.take_label(id, name), label("", ""), "cleared");

    peer.clunk(&mut export, 5);
    peer.lopen(&mut export, 6, 1).unwrap();
    peer.write(&mut export, 6, b"x\ny").unwrap();
    export.end_window(id, name, WindowEnd::Policy);
    assert_eq!(peer.write(&mut export, 6, b"x\ny"), Err(ESTALE));
    assert_eq!(export.take_label(id, name), None);
}
