use super::*;
use rustix::fs::{Mode, OFlags};
use rustix::net::SocketType;
use sophia_9p_client::{
    pipeline::{Pipeline, PipelineError, Reply},
    records::Fid,
};
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Component, Path};
use std::time::{Duration, Instant};

/// Pins the selected generation directory. No method changes working directory
/// or follows a replacement `current` name after construction.
pub struct Namespace {
    directory: File,
    discovery: Discovery,
}
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

impl Namespace {
    pub fn from_env() -> io::Result<Self> {
        let path = std::env::var_os(DIRECTORY_ENV).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Session supplied no namespace directory",
            )
        })?;
        Self::open(Path::new(&path))
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(invalid("namespace directory must be absolute"));
        }
        let mut directory = File::from(rustix::fs::open("/", DIRECTORY, Mode::empty())?);
        for part in path.components() {
            match part {
                Component::RootDir => (),
                Component::Normal(name) => {
                    directory = File::from(rustix::fs::openat(
                        &directory,
                        name,
                        DIRECTORY,
                        Mode::empty(),
                    )?)
                }
                _ => return Err(invalid("namespace directory traversal")),
            }
        }
        let file = File::from(rustix::fs::openat(
            &directory,
            DISCOVERY_FILE,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?);
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return Err(invalid("discovery must be a bounded regular file"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        let discovery =
            Discovery::parse(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Self {
            directory,
            discovery,
        })
    }
    pub fn discovery(&self) -> &Discovery {
        &self.discovery
    }

    /// Nonblocking local connect. Availability is only descriptive; the caller
    /// decides retry policy and must authenticate the returned stream.
    pub fn connect(&self, name: &str) -> io::Result<UnixStream> {
        let endpoint = self.discovery.endpoint(name).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "endpoint absent from this view")
        })?;
        self.connect_path(&endpoint.path)
    }

    pub(super) fn connect_path(&self, path: &str) -> io::Result<UnixStream> {
        self.connect_socket(path, SocketType::STREAM, None)
            .map(UnixStream::from)
    }

    /// Open a read-only snapshot on a freshly attached, provisioned inspection
    /// connection. Call once on a worker, before other operations. The three
    /// second budget includes transport selection. Missing discovery or a
    /// clean refusal keeps the socket. On error retire the connection.
    pub fn open_inspection_snapshot(
        &self,
        role: &mut Pipeline,
        root: Fid,
    ) -> Result<Fid, PipelineError> {
        self.open_initial_file(role, root, b"snapshot")
    }

    /// Open the read-only `api` file on a freshly authenticated portal-client
    /// root. Same worker, deadline and fallback rules as
    /// [Self::open_inspection_snapshot]. Keep the launch relay alive.
    pub fn open_portal_api(&self, role: &mut Pipeline, root: Fid) -> Result<Fid, PipelineError> {
        self.open_initial_file(role, root, b"api")
    }

    fn open_initial_file(
        &self,
        role: &mut Pipeline,
        root: Fid,
        name: &[u8],
    ) -> Result<Fid, PipelineError> {
        if !role.is_quiescent()
            || role.fid_count() != 1
            || !role.owns_fid(root)
            || role.limits().max_fids < 2
        {
            return Err(PipelineError::Limit(
                "expected a fresh role attach and a free fid",
            ));
        }
        let end = Instant::now() + Duration::from_secs(3);
        #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
        let side = if role.limits().max_fids >= 3 {
            match self.inspection_channel(std::os::fd::AsFd::as_fd(role)) {
                Ok(side) => side,
                Err(e) if e.kind() == io::ErrorKind::Unsupported => None,
                Err(e) => return Err(PipelineError::Io(e.kind())),
            }
        } else {
            None
        };

        // The ordinary round trip lets Session pair the side channel before discovery.
        let (tag, fid) = role.walk(root, &[name])?;
        match role.wait(tag, end)? {
            Reply::Walk(qids) if qids.len() == 1 => {}
            Reply::Error(e) => return Err(PipelineError::Remote(e)),
            _ => return Err(PipelineError::Protocol("incomplete initial walk")),
        }
        let tag = role.lopen(fid, 0)?;
        match role.wait(tag, end)? {
            Reply::Lopen { .. } => {}
            Reply::Error(e) => return Err(PipelineError::Remote(e)),
            _ => return Err(PipelineError::Protocol("expected initial open")),
        }
        #[cfg(all(target_pointer_width = "64", target_has_atomic = "64"))]
        if let Some(side) = side {
            use rustix::event::{PollFd, PollFlags, poll};
            role.discover_local_transport(root, side, Instant::now())?;
            while let Some(deadline) = role.control_deadline() {
                let left = end
                    .min(deadline)
                    .checked_duration_since(Instant::now())
                    .ok_or(PipelineError::Timeout)?;
                let interest = role.io_interest()?;
                if !interest.immediate {
                    let mut events = PollFlags::IN;
                    if interest.writable {
                        events |= PollFlags::OUT;
                    }
                    let side = role
                        .local_transport_source()
                        .ok_or(PipelineError::Protocol("missing transport channel"))?;
                    let mut fds = [
                        PollFd::new(&*role, events),
                        PollFd::from_borrowed_fd(side, role.control_interest()),
                    ];
                    let timeout = left.try_into().map_err(|_| PipelineError::Timeout)?;
                    match poll(&mut fds, Some(&timeout)) {
                        Ok(_) => {}
                        Err(rustix::io::Errno::INTR) => continue,
                        Err(e) => return Err(PipelineError::Io(io::Error::from(e).kind())),
                    }
                }
                role.poll()?;
            }
        }
        Ok(fid)
    }

    /// Call once on the admitted inspection stream before its first file
    /// operation. After that round trip pass the channel to local discovery.
    /// A view without the listener stays on its original socket.
    pub fn inspection_channel(&self, stream: BorrowedFd<'_>) -> io::Result<Option<OwnedFd>> {
        match self.connect_socket("transport", SocketType::SEQPACKET, Some(stream)) {
            Ok(side) => Ok(Some(side)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Connect a Channel endpoint beside its advertised role in this
    /// pinned view. The caller authenticates the role and supplies the
    /// checked leaf from Channel. No inspection pairing is performed.
    pub fn image_channel(&self, role: &str, endpoint: &str) -> io::Result<OwnedFd> {
        let role = self
            .discovery
            .endpoint(role)
            .ok_or_else(|| invalid("missing role"))?;
        if !(1..=64).contains(&endpoint.len())
            || matches!(endpoint, "." | "..")
            || !endpoint
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return Err(invalid("invalid image endpoint"));
        }
        let path = Path::new(&role.path).with_file_name(endpoint);
        self.connect_socket(
            path.to_str().ok_or_else(|| invalid("invalid path"))?,
            SocketType::SEQPACKET,
            None,
        )
    }

    fn connect_socket(
        &self,
        path: &str,
        kind: SocketType,
        role: Option<BorrowedFd<'_>>,
    ) -> io::Result<OwnedFd> {
        let mut directory = self.directory.try_clone()?;
        let mut parts = path.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_some() {
                directory = File::from(rustix::fs::openat(
                    &directory,
                    part,
                    DIRECTORY,
                    Mode::empty(),
                )?);
                continue;
            }
            let node = File::from(rustix::fs::openat(
                &directory,
                part,
                OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )?);
            if !node.metadata()?.file_type().is_socket() {
                return Err(invalid("endpoint is not a socket"));
            }
            let address =
                rustix::net::SocketAddrUnix::new(format!("/proc/self/fd/{}", node.as_raw_fd()))?;
            let socket = rustix::net::socket_with(
                rustix::net::AddressFamily::UNIX,
                kind,
                rustix::net::SocketFlags::CLOEXEC | rustix::net::SocketFlags::NONBLOCK,
                None,
            )?;
            if let Some(role) = role {
                let mut name = [0; 32];
                if rustix::rand::getrandom(&mut name, rustix::rand::GetRandomFlags::NONBLOCK)?
                    != name.len()
                {
                    return Err(invalid("short transport name"));
                }
                // Linux keeps distinct abstract name spaces for the two socket types.
                let pair = rustix::net::SocketAddrUnix::new_abstract_name(&name)?;
                rustix::net::bind(&socket, &pair)?;
                rustix::net::bind(role, &pair)?;
            }
            rustix::net::connect(&socket, &address)?;
            return Ok(socket);
        }
        Err(invalid("empty endpoint"))
    }
}
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
