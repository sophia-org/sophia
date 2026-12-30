//! The connection that Session serves, with every window it may have.
use super::application::Login;
use super::*;
use sophia_9p::unix::Wake;
use sophia_9p_authority::windows::{MAX_WINDOWS, WindowConnection};
use sophia_file_authentication::FileAuthenticationFactory;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;

struct Logins;

impl FileAuthenticationFactory for Logins {
    fn create(
        &mut self,
        _: ConnectionId,
        _: Instant,
        _: Wake,
    ) -> Result<Box<dyn FileAuthentication>, Errno> {
        Ok(Box::new(Login {
            verified: Arc::new(AtomicBool::new(true)),
            admitted: false,
        }))
    }
}

struct Served {
    windows: WindowConnection,
    peer: UnixStream,
}

impl Served {
    /// The type and body of the one reply, or none for a request that waits.
    fn ask(&mut self, tag: u16, kind: u8, body: &[u8]) -> Option<(u8, Vec<u8>)> {
        let mut frame = (7 + body.len() as u32).to_le_bytes().to_vec();
        frame.push(kind);
        frame.extend(tag.to_le_bytes());
        frame.extend(body);
        self.peer.write_all(&frame).unwrap();
        for _ in 0..3 {
            assert!(self.windows.poll().unwrap());
        }
        let mut reply = [0; 8192];
        match self.peer.read(&mut reply) {
            Ok(n) => {
                assert_eq!(reply[..4], (n as u32).to_le_bytes(), "one reply");
                assert_eq!(reply[5..7], tag.to_le_bytes());
                Some((reply[4], reply[7..n].to_vec()))
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => None,
            Err(error) => panic!("{error}"),
        }
    }

    fn done(&mut self, kind: u8, body: &[u8]) -> Vec<u8> {
        let tag = if kind == 100 { u16::MAX } else { 1 };
        let (reply, body) = self.ask(tag, kind, body).expect("no reply");
        assert_eq!(reply, kind + 1, "{body:?}");
        body
    }

    fn walk(&mut self, fid: u32, path: &[&[u8]]) {
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend(fid.to_le_bytes());
        body.extend((path.len() as u16).to_le_bytes());
        for part in path {
            body.extend((part.len() as u16).to_le_bytes());
            body.extend(*part);
        }
        let walked = self.done(110, &body);
        assert_eq!(walked[..2], (path.len() as u16).to_le_bytes());
    }

    fn open(&mut self, fid: u32, path: &[&[u8]], flags: u32) {
        self.walk(fid, path);
        self.done(12, &[fid.to_le_bytes(), flags.to_le_bytes()].concat());
    }

    fn write(&mut self, fid: u32, bytes: &[u8]) {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend((bytes.len() as u32).to_le_bytes());
        body.extend(bytes);
        self.done(118, &body);
    }

    fn read_body(fid: u32) -> Vec<u8> {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(0u64.to_le_bytes());
        body.extend(160u32.to_le_bytes());
        body
    }

    fn read(&mut self, fid: u32) -> Vec<u8> {
        self.done(116, &Self::read_body(fid))[4..].to_vec()
    }
}

#[test]
fn every_window_can_hold_its_files_and_wait_on_both() {
    let (stream, peer) = UnixStream::pair().unwrap();
    peer.set_nonblocking(true).unwrap();
    let grant = ring_grant().with_pull();
    let (windows, _link) = WindowConnection::adopt(
        stream,
        ImagePath::Granted(grant),
        Arc::from(&b"keymap"[..]),
        Box::new(Logins),
        Box::new(|| {}),
    )
    .unwrap();
    let mut app = Served { windows, peer };
    let mut version = 8192u32.to_le_bytes().to_vec();
    version.extend(8u16.to_le_bytes());
    version.extend(b"9P2000.L");
    app.done(100, &version);
    let login = |fids: &[u32]| {
        let mut body: Vec<u8> = fids.iter().flat_map(|fid| fid.to_le_bytes()).collect();
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        body
    };
    app.done(102, &login(&[9]));
    app.done(104, &login(&[0, 9]));
    app.open(1, &[b"app-v1"], 2);
    app.open(2, &[b"pixel-channel-pull-v1"], 0);
    app.open(3, &[b"keymap"], 0);
    let (files, id) = app.windows.files();
    assert!(files.files_mut().channel_opened(id));
    let mut waiting = Vec::new();
    for n in 1..=MAX_WINDOWS as u32 {
        let create = AppRequest::Create {
            request: n.into(),
            width: 0,
            height: 0,
        };
        app.write(1, &create.encode().unwrap());
        let AppReply::Created { window, .. } = AppReply::decode(&app.read(1)).unwrap() else {
            panic!("window {n}")
        };
        let (name, fid) = (window.as_bytes(), n * 16);
        app.walk(fid, &[WINDOWS, name]);
        app.open(fid + 1, &[WINDOWS, name, EVENTS], 2);
        app.open(fid + 2, &[WINDOWS, name, b"label"], 1);
        let (files, id) = app.windows.files();
        assert!(files.files_mut().configure(id, window, (64, 32), 120));
        app.read(fid + 1);
        app.write(fid + 1, &WindowAck { serial: 1 }.encode().unwrap());
        let (files, id) = app.windows.files();
        let enabled = files
            .files_mut()
            .enable_pull(id, window, grant, record(b"SP1D"));
        enabled.unwrap();
        app.open(fid + 3, &[WINDOWS, name, FILE], 2);
        assert_eq!(app.read(fid + 3), record::<88>(b"SP1D"));
        waiting.extend([fid + 1, fid + 3]);
    }
    for (n, fid) in waiting.into_iter().enumerate() {
        let answer = app.ask(100 + n as u16, 116, &Served::read_body(fid));
        assert_eq!(answer, None, "read {n} waits");
    }
}
