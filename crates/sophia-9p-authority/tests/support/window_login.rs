//! The export behind the login wrapper that Session uses. The verdicts are
//! supplied here: this is no evidence of launch authentication.
use super::*;
use sophia_9p::{Fid, authentication::Attempt};
use sophia_file_authentication::{AuthenticatedFiles, FileAuthentication, ProtectedFiles};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const ID: ConnectionId = ConnectionId(1);

struct Login {
    verified: Arc<AtomicBool>,
    admitted: bool,
}

impl FileAuthentication for Login {
    fn claims(&self, _: &AttachContext<'_>) -> Result<(), Errno> {
        Ok(())
    }
    fn begin(&mut self, afid: Fid, _: Instant) -> Result<Attempt, Errno> {
        Ok(Attempt {
            server: 1,
            connection: ID,
            session: 1,
            audience: 1,
            wire_generation: 1,
            attempt_generation: 1,
            afid: afid.0,
        })
    }
    fn read(&mut self, _: Attempt, _: u64, _: u32, _: Instant) -> Result<ReadOutcome, Errno> {
        Err(Errno::EACCES)
    }
    fn commit(&mut self, _: Attempt, _: Instant) -> Result<(), Errno> {
        self.admitted = self.verified.load(Relaxed);
        self.admitted.then_some(()).ok_or(Errno::EACCES)
    }
    fn check(&mut self, _: ConnectionId, _: Instant) -> Result<(), Errno> {
        let live = self.admitted && self.verified.load(Relaxed);
        live.then_some(()).ok_or(Errno::ESTALE)
    }
    fn release(&mut self, _: Attempt, _: Instant) {}
    fn reset(&mut self, _: Instant) -> Result<(), Errno> {
        self.admitted = false;
        Ok(())
    }
    fn close(&mut self, _: Instant) {
        self.admitted = false;
    }
    fn poll(&mut self, _: Instant) -> Result<(), Errno> {
        Ok(())
    }
    fn drained(&self) -> bool {
        true
    }
    fn admitted(&self) -> bool {
        self.admitted
    }
    fn admission_context(&self) -> Option<ClientAdmissionContext> {
        self.admitted.then(|| admission(ID.0))
    }
    fn wait(&self, _: Instant) -> Duration {
        Duration::MAX
    }
}

struct Application {
    files: AuthenticatedFiles<WindowExport>,
    wire: Connection<AuthenticatedFiles<WindowExport>>,
    verified: Arc<AtomicBool>,
}

impl Application {
    fn new() -> Self {
        let verified = Arc::new(AtomicBool::new(true));
        let mut files = AuthenticatedFiles::pending(WindowExport::new());
        files.files_mut().expect(ID, ImagePath::TestProducer);
        let login = Login {
            verified: verified.clone(),
            admitted: false,
        };
        files.install(Box::new(login)).unwrap();
        let mut application = Self {
            files,
            wire: Connection::new(ID, None, Limits::default()),
            verified,
        };
        application.version();
        application
    }

    fn send(&mut self, kind: u8, body: &[u8]) {
        let mut frame = (7 + body.len() as u32).to_le_bytes().to_vec();
        frame.push(kind);
        frame.extend(if kind == 100 { u16::MAX } else { 1 }.to_le_bytes());
        frame.extend(body);
        self.wire.receive(&mut self.files, &frame).unwrap();
    }

    fn ask(&mut self, kind: u8, body: &[u8]) -> Answer {
        self.send(kind, body);
        let reply = self.wire.output().to_vec();
        self.wire.sent(reply.len());
        let size = u32::from_le_bytes(reply[..4].try_into().unwrap()) as usize;
        assert_eq!(size, reply.len(), "one reply to request {kind}");
        if reply[4] == 7 {
            return Err(u32::from_le_bytes(reply[7..11].try_into().unwrap()));
        }
        Ok(reply[7..].to_vec())
    }

    fn version(&mut self) {
        let mut body = 8192u32.to_le_bytes().to_vec();
        body.extend(8u16.to_le_bytes());
        body.extend(b"9P2000.L");
        self.ask(100, &body).unwrap();
    }

    fn auth(&mut self, afid: u32) -> Answer {
        let mut body = afid.to_le_bytes().to_vec();
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        self.ask(102, &body)
    }

    fn attach(&mut self, fid: u32, afid: u32) -> Answer {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(afid.to_le_bytes());
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        self.ask(104, &body)
    }

    /// Walks from the root and opens `app-v1` at `fid`.
    fn open_app(&mut self, root: u32, fid: u32) -> Answer {
        let mut body = root.to_le_bytes().to_vec();
        body.extend(fid.to_le_bytes());
        body.extend(1u16.to_le_bytes());
        body.extend(6u16.to_le_bytes());
        body.extend(b"app-v1");
        self.ask(110, &body)?;
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(2u32.to_le_bytes());
        self.ask(12, &body)
    }

    fn epoch(&self) -> Option<Epoch> {
        self.files.files().clients.get(&ID).map(|c| c.epoch)
    }
}

#[test]
fn only_a_verified_login_attaches_an_application_and_only_once() {
    let mut app = Application::new();
    assert_eq!(app.attach(0, u32::MAX), Err(EACCES), "no login");
    let qid = app.auth(9).unwrap();
    let path = u64::from_le_bytes(qid[5..13].try_into().unwrap());
    assert!(path & 7 == 7, "no file has this number");

    app.verified.store(false, Relaxed);
    assert_eq!(app.attach(0, 9), Err(EACCES));
    assert_eq!(app.epoch(), None, "a refused login leaves nothing behind");

    app.verified.store(true, Relaxed);
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    assert_eq!(app.attach(5, 9), Err(EACCES));
    assert_eq!(app.attach(5, u32::MAX), Err(EACCES));
}

#[test]
fn a_reset_ends_the_windows_and_asks_for_a_new_login() {
    let mut app = Application::new();
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    let before = app.epoch().unwrap();

    app.version();
    assert_eq!(app.epoch(), None);
    assert_eq!(app.attach(0, u32::MAX), Err(EACCES));
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    assert_ne!(app.epoch(), Some(before));
    app.open_app(0, 1).unwrap();
}

#[test]
fn an_ended_login_or_a_revoked_connection_reaches_no_file() {
    let mut app = Application::new();
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.verified.store(false, Relaxed);
    assert_eq!(app.open_app(0, 1), Err(ESTALE));

    app.verified.store(true, Relaxed);
    assert!(app.files.files_mut().revoke(ID));
    assert_eq!(app.open_app(0, 1), Err(ESTALE));
    assert_eq!(app.attach(5, 9), Err(EACCES), "revoked for good");
    app.version();
    app.auth(9).unwrap();
    assert_eq!(app.attach(0, 9), Err(EACCES));
}

#[test]
fn the_first_keymap_is_there_from_the_login_on_and_after_a_reset() {
    let mut app = Application::new();
    let files = app.files.files_mut();
    let long = vec![b' '; crate::windows::MAX_KEYMAP_BYTES + 1];
    assert!(!files.start_with_keymap(long.into()) && !files.start_with_keymap(Arc::from([])));
    assert!(files.start_with_keymap(Arc::from(&b"keymap"[..])));
    for _ in 0..2 {
        app.auth(9).unwrap();
        app.attach(0, 9).unwrap();
        let client = &app.files.files().clients[&ID];
        assert_eq!(client.keymap, Some((1, Arc::from(&b"keymap"[..]))));
        app.version();
    }
}

#[test]
fn login_numbers_run_out_before_they_repeat() {
    let mut files = WindowExport::new();
    files.logins = (u64::MAX >> 3) - 1;
    assert_eq!(files.allocate_auth_qid(), Ok(u64::MAX));
    for _ in 0..2 {
        assert_eq!(files.allocate_auth_qid(), Err(Errno::ENOSPC));
    }
}

#[test]
fn a_reset_drops_an_open_window_the_keymap_and_an_unread_answer() {
    let mut app = Application::new();
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    app.open_app(0, 1).unwrap();
    let keymap = Arc::from(&b"keymap"[..]);
    assert!(app.files.files_mut().publish_keymap(ID, keymap));
    let create = AppRequest::Create {
        request: 1,
        width: 0,
        height: 0,
    };
    let mut body = 1u32.to_le_bytes().to_vec();
    body.extend(0u64.to_le_bytes());
    body.extend((APPLICATION_RECORD_BYTES as u32).to_le_bytes());
    body.extend(create.encode().unwrap());
    app.ask(118, &body).unwrap();
    let client = &app.files.files().clients[&ID];
    assert_eq!((client.windows.len(), client.replies.len()), (1, 1));

    app.version();
    app.auth(9).unwrap();
    app.attach(0, 9).unwrap();
    let client = &app.files.files().clients[&ID];
    assert!(client.windows.is_empty() && client.replies.is_empty());
    assert!(client.keymap.is_none() && !client.app_open && !client.creating);
}

#[cfg(feature = "test-support")]
#[path = "window_pull.rs"]
mod pull;
