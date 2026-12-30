//! One outstanding 9P request. The deadline includes intervening journal events.
use super::*;
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use sophia_9p_client::pipeline::{Pipeline, Reply};
use sophia_9p_records::Fid;

pub(super) struct Wire {
    pipe: Pipeline,
    root: Fid,
    events: Fid,
    submit: Fid,
    ack: Fid,
    offset: u64,
    batch: Vec<u8>,
    at: usize,
    pub until: Instant,
}

fn open(pipe: &mut Pipeline, root: Fid, name: &[u8], mode: u32, until: Instant) -> Result<Fid> {
    let (tag, fid) = pipe.walk(root, &[name])?;
    check(
        matches!(pipe.wait(tag,until)?,Reply::Walk(ref q) if q.len()==1),
        "walk",
    )?;
    let tag = pipe.lopen(fid, mode)?;
    check(
        matches!(pipe.wait(tag, until)?, Reply::Lopen { .. }),
        "open",
    )?;
    Ok(fid)
}

impl Wire {
    pub fn connect(path: &Path, verified: Option<UnixStream>) -> Result<Self> {
        let until = Instant::now() + WAIT;
        let mut pipe = match verified {
            Some(role) => Pipeline::over(role, Default::default(), WAIT)?,
            None => Pipeline::connect(path, Default::default(), WAIT)?,
        };
        let (tag, auth) = pipe.auth(b"", b"")?;
        check(matches!(pipe.wait(tag, until)?, Reply::Auth(_)), "auth")?;
        let (tag, root) = pipe.attach_with_afid(auth, b"", b"")?;
        check(matches!(pipe.wait(tag, until)?, Reply::Attach(_)), "attach")?;
        let events = open(&mut pipe, root, b"events", 0, until)?;
        let submit = open(&mut pipe, root, b"submit", 1, until)?;
        let ack = open(&mut pipe, root, b"ack", 1, until)?;
        Ok(Self {
            pipe,
            root,
            events,
            submit,
            ack,
            offset: 0,
            batch: vec![],
            at: 0,
            until,
        })
    }

    pub fn check_peer(&self) -> Result<()> {
        let server = net::sockopt::socket_peercred(&self.pipe)?;
        check(
            server.uid == rustix::process::geteuid() && server.pid.as_raw_nonzero().get() > 0,
            "invalid role peer",
        )
    }

    pub fn stream(&self, path: &Path) -> Result<UnixStream> {
        let fd = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            None,
        )?;
        net::connect(
            &fd,
            &SocketAddrUnix::new(path.with_file_name("pixel-v1.sock"))?,
        )?;
        let server = net::sockopt::socket_peercred(&self.pipe)?;
        check(
            net::sockopt::socket_peercred(&fd)? == server,
            "different stream peer",
        )?;
        let stream = UnixStream::from(fd);
        stream.set_nonblocking(false)?;
        Ok(stream)
    }

    pub fn control(&mut self, file: &[u8]) -> Result<Fid> {
        open(&mut self.pipe, self.root, file, 2, self.until)
    }

    pub fn write(&mut self, fid: Fid, bytes: &[u8]) -> Result<()> {
        let tag = self.pipe.write(fid, 0, bytes)?;
        match self.pipe.wait(tag, self.until)? {
            Reply::Write(n) if n as usize == bytes.len() => Ok(()),
            r => Err(format!("9P write: {r:?}").into()),
        }
    }

    fn read(&mut self, fid: Fid, offset: u64) -> Result<Vec<u8>> {
        let tag = self.pipe.read(fid, offset, 65500)?;
        match self.pipe.wait(tag, self.until)? {
            Reply::Read(bytes) if !bytes.is_empty() => Ok(bytes),
            _ => Err("9P read failed".into()),
        }
    }

    pub fn discover(&mut self, fid: Fid) -> Result<Vec<u8>> {
        self.read(fid, 0)
    }

    pub fn stage(&mut self, header: ShellFileHeader, bytes: &[u8]) -> Result<Fid> {
        let fid = open(&mut self.pipe, self.root, b"transaction", 2, self.until)?;
        self.write(fid, bytes)?;
        let submit = encode_shell_file_submit(ShellFileSubmit {
            connection_epoch: header.connection_epoch,
            submission_id: header.submission_id,
            candidate_bytes: bytes.len().try_into()?,
        })
        .map_err(codec)?;
        self.write(self.submit, &submit)?;
        Ok(fid)
    }

    pub fn clear(&mut self, fid: Fid) -> Result<()> {
        let tag = self.pipe.clunk(fid)?;
        check(self.pipe.wait(tag, self.until)? == Reply::Clunk, "clunk")
    }

    pub fn batch_finished(&self) -> bool {
        self.at == self.batch.len()
    }

    pub fn next(&mut self, profile: Profile) -> Result<Vec<u8>> {
        check(Instant::now() < self.until, "event deadline")?;
        if self.at == self.batch.len() {
            self.batch = self.read(self.events, self.offset)?;
            self.offset += self.batch.len() as u64;
            self.at = 0;
        }
        let rest = &self.batch[self.at..];
        let start = if rest.starts_with(&profile.prefix) {
            4
        } else {
            0
        };
        let len = u32::from_le_bytes(
            rest.get(start..start + 4)
                .ok_or("short header")?
                .try_into()?,
        ) as usize;
        check((8..=rest.len()).contains(&len), "partial event")?;
        self.at += len;
        Ok(rest[..len].to_vec())
    }

    pub fn acknowledge(&mut self, epoch: u64, sequence: u64) -> Result<()> {
        let bytes = encode_shell_file_ack(ShellFileAck {
            connection_epoch: epoch,
            sequence,
        })
        .map_err(codec)?;
        self.write(self.ack, &bytes)
    }
}
