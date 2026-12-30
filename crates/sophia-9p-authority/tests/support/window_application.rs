//! An application's connection behind the login wrapper that Session uses, with
//! a supplied verdict. The unit tests and the served root share it.
use super::*;

pub struct Login {
    pub verified: Arc<AtomicBool>,
    pub admitted: bool,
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

pub struct Application {
    pub files: AuthenticatedFiles<WindowExport>,
    pub wire: Connection<AuthenticatedFiles<WindowExport>>,
    pub verified: Arc<AtomicBool>,
}

impl Application {
    pub fn new(images: ImagePath) -> Self {
        let verified = Arc::new(AtomicBool::new(true));
        let mut files = AuthenticatedFiles::pending(WindowExport::new());
        files.files_mut().expect(ID, images);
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

    pub fn send(&mut self, kind: u8, body: &[u8]) {
        let mut frame = (7 + body.len() as u32).to_le_bytes().to_vec();
        frame.push(kind);
        frame.extend(if kind == 100 { u16::MAX } else { 1 }.to_le_bytes());
        frame.extend(body);
        self.wire.receive(&mut self.files, &frame).unwrap();
    }

    pub fn ask(&mut self, kind: u8, body: &[u8]) -> Answer {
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

    pub fn version(&mut self) {
        let mut body = 8192u32.to_le_bytes().to_vec();
        body.extend(8u16.to_le_bytes());
        body.extend(b"9P2000.L");
        self.ask(100, &body).unwrap();
    }

    pub fn auth(&mut self, afid: u32) -> Answer {
        let mut body = afid.to_le_bytes().to_vec();
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        self.ask(102, &body)
    }

    pub fn attach(&mut self, fid: u32, afid: u32) -> Answer {
        let mut body = fid.to_le_bytes().to_vec();
        body.extend(afid.to_le_bytes());
        body.extend([0; 4]);
        body.extend(u32::MAX.to_le_bytes());
        self.ask(104, &body)
    }

    /// Walks from the root and opens `app-v1` at `fid`.
    pub fn open_app(&mut self, root: u32, fid: u32) -> Answer {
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
}
