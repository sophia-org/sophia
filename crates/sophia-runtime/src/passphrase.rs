//! How a program that asks for a passphrase gets the prompt that Session starts.
//!
//! gpg-agent starts `sophia passphrase` as its prompt. That hands its stdin and
//! stdout, two pipes, to Session and stays until the prompt is over. It names no
//! program. Nothing here reads or writes the pipes.
use crate::host_domain::HostDomain;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{FileType, OFlags, fcntl_getfl, fstat};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use std::io::{self, ErrorKind, IoSlice, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long a connection may take to hand its pipes over.
pub const HANDOVER_LIMIT: Duration = Duration::from_secs(2);
/// How long the connector waits for Session's word.
const ANSWER_LIMIT: Duration = Duration::from_secs(5);
/// Connections that have not handed anything over yet.
const WAITING: usize = 4;
const DIRECTORY: &str = "sophia-passphrase-";
const SOCKET: &str = "ask";
const RECORD: &[u8; 8] = b"spassph1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum PassphraseAnswer {
    Started = b's',
    Busy = b'b',
    Refused = b'r',
}

/// The connector. Dropping this tells it that the prompt is over.
pub struct PassphraseAsker(UnixStream);

impl PassphraseAsker {
    pub fn answer(&self, answer: PassphraseAnswer) {
        // One byte in an empty socket does not wait. If the peer is gone, so is the question.
        let _ = (&self.0).write(&[answer as u8]);
    }

    /// Nobody waits for the passphrase any more.
    pub fn gone(&self) -> bool {
        over(&self.0)
    }
}

impl Drop for PassphraseAsker {
    fn drop(&mut self) {
        // The worker holds a copy, so that closing this one would not be seen.
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}

fn over(stream: &UnixStream) -> bool {
    sophia_linux_peer::peer_gone(stream.as_fd()).unwrap_or(true)
}

pub struct PassphraseRequest {
    /// What the prompt reads and what it writes.
    pub pipes: [OwnedFd; 2],
    pub asker: PassphraseAsker,
}

struct Shared {
    stopped: AtomicBool,
    owner_wake: sophia_wake::WakeSlot,
}

/// Binding it is Session's decision: only with the entry in the config.
pub struct PassphraseService {
    directory: PathBuf,
    requests: Receiver<PassphraseRequest>,
    shared: Arc<Shared>,
    worker_wake: sophia_wake::Notifier,
    thread: Option<JoinHandle<()>>,
}

/// A directory of this user that nobody else can enter.
fn private(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        path.is_absolute()
            && metadata.is_dir()
            && metadata.uid() == rustix::process::geteuid().as_raw()
            && metadata.mode() & 0o077 == 0
    })
}

impl PassphraseService {
    pub fn bind(runtime: &Path) -> io::Result<Self> {
        if !private(runtime) {
            return Err(io::Error::new(
                ErrorKind::PermissionDenied,
                "the runtime directory must be private and owned",
            ));
        }
        let domain = HostDomain::new()?;
        let wake = sophia_wake::Wake::new()?;
        let worker_wake = wake.notifier();
        let shared = Arc::new(Shared {
            stopped: AtomicBool::new(false),
            owner_wake: Default::default(),
        });
        let mut nonce = [0_u8; 16];
        rustix::rand::getrandom(&mut nonce, rustix::rand::GetRandomFlags::empty())?;
        let directory = runtime.join(format!("{DIRECTORY}{:032x}", u128::from_ne_bytes(nonce)));
        std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
        let setup = (|| {
            let socket = directory.join(SOCKET);
            let listener = UnixListener::bind(&socket)?;
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
            listener.set_nonblocking(true)?;
            let (sender, requests) = sync_channel(1);
            let state = shared.clone();
            let thread = std::thread::Builder::new()
                .name("sophia-passphrase".into())
                .spawn(move || {
                    run(&listener, &wake, &domain, &state, &sender);
                    state.stopped.store(true, Ordering::Release);
                    state.owner_wake.notify();
                })?;
            Ok((requests, thread))
        })();
        match setup {
            Ok((requests, thread)) => Ok(Self {
                directory,
                requests,
                shared,
                worker_wake,
                thread: Some(thread),
            }),
            Err(error) => {
                let _ = std::fs::remove_file(directory.join(SOCKET));
                let _ = std::fs::remove_dir(&directory);
                Err(error)
            }
        }
    }

    pub fn set_owner_wake(&self, wake: sophia_wake::Notifier) {
        self.shared.owner_wake.set(wake);
    }

    /// Never waits.
    pub fn try_request(&self) -> Option<PassphraseRequest> {
        self.requests.try_recv().ok()
    }

    /// Not after an error of the socket. Nobody can connect to it any more then.
    pub fn is_running(&self) -> bool {
        !self.shared.stopped.load(Ordering::Acquire)
    }
}

impl Drop for PassphraseService {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
        self.worker_wake.notify();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(self.directory.join(SOCKET));
        let _ = std::fs::remove_dir(&self.directory);
    }
}

/// A pipe of which the caller holds this end and no other.
fn pipe_end(end: &OwnedFd, mode: OFlags) -> bool {
    fstat(end).is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Fifo)
        && fcntl_getfl(end).is_ok_and(|flags| flags & OFlags::ACCMODE == mode)
}

/// None while nothing has come.
fn receive(stream: &UnixStream) -> Option<Result<[OwnedFd; 2], ()>> {
    let mut record = [0; RECORD.len() + 1];
    let mut received = match sophia_linux_peer::receive_rights(stream.as_fd(), &mut record) {
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
            return None;
        }
        Err(_) => return Some(Err(())),
        Ok(received) => received,
    };
    let whole = received.count == 2 && record.get(..received.bytes) == Some(&RECORD[..]);
    let ends = (
        received.descriptors[0].take(),
        received.descriptors[1].take(),
    );
    Some(match ends {
        (Some(input), Some(output))
            if whole && pipe_end(&input, OFlags::RDONLY) && pipe_end(&output, OFlags::WRONLY) =>
        {
            Ok([input, output])
        }
        _ => Err(()),
    })
}

fn run(
    listener: &UnixListener,
    wake: &sophia_wake::Wake,
    domain: &HostDomain,
    shared: &Shared,
    sender: &SyncSender<PassphraseRequest>,
) {
    let mut waiting: Vec<(UnixStream, Instant)> = Vec::new();
    let mut open: Option<UnixStream> = None;
    while !shared.stopped.load(Ordering::Acquire) {
        if wake.clear().is_err() {
            return;
        }
        if open.as_ref().is_some_and(over) {
            open = None;
            // The owner ends the prompt if it was the connector that left.
            shared.owner_wake.notify();
        }
        while waiting.len() < WAITING {
            match listener.accept() {
                Ok((stream, _)) => {
                    if stream.set_nonblocking(true).is_ok() && domain.admit(&stream, &[]).is_ok() {
                        waiting.push((stream, Instant::now() + HANDOVER_LIMIT));
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return,
            }
        }
        for (stream, until) in std::mem::take(&mut waiting) {
            let Some(pipes) = receive(&stream) else {
                if Instant::now() < until {
                    waiting.push((stream, until));
                }
                continue;
            };
            let asker = PassphraseAsker(stream);
            let Ok(pipes) = pipes else {
                asker.answer(PassphraseAnswer::Refused);
                continue;
            };
            if open.is_some() {
                asker.answer(PassphraseAnswer::Busy);
                continue;
            }
            let Ok(watched) = asker.0.try_clone() else {
                asker.answer(PassphraseAnswer::Refused);
                continue;
            };
            // A request that the owner has not taken is dropped here, which ends it.
            if sender.try_send(PassphraseRequest { pipes, asker }).is_ok() {
                open = Some(watched);
                shared.owner_wake.notify();
            }
        }
        let mut fds = vec![PollFd::new(wake, PollFlags::IN)];
        if waiting.len() < WAITING {
            fds.push(PollFd::new(listener, PollFlags::IN));
        }
        fds.extend(
            waiting
                .iter()
                .map(|(stream, _)| PollFd::new(stream, PollFlags::IN)),
        );
        fds.extend(
            open.iter()
                .map(|stream| PollFd::new(stream, PollFlags::RDHUP)),
        );
        let next = waiting.iter().map(|(_, until)| *until).min();
        let next = next.map(|until| {
            // One more, as poll rounds down.
            let left = until.saturating_duration_since(Instant::now()) + Duration::from_millis(1);
            Timespec {
                tv_sec: left.as_secs() as _,
                tv_nsec: left.subsec_nanos() as _,
            }
        });
        match poll(&mut fds, next.as_ref()) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(_) => return,
        }
    }
}

/// The connector: hands its two pipes to this user's login and stays until the
/// prompt is over or whoever asked is gone. An error means that no prompt came.
pub fn ask(runtime: &Path, input: BorrowedFd<'_>, output: BorrowedFd<'_>) -> io::Result<()> {
    let mut logins = Vec::new();
    for entry in std::fs::read_dir(runtime)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with(DIRECTORY) || !private(&entry.path()) {
            continue;
        }
        // A login that crashed leaves a socket at which nobody answers.
        if let Ok(stream) = UnixStream::connect(entry.path().join(SOCKET)) {
            logins.push(stream);
        }
    }
    if logins.len() > 1 {
        return Err(io::Error::other("more than one login offers a prompt"));
    }
    let Some(login) = logins.pop() else {
        return Err(io::Error::other("no login offers a prompt"));
    };
    let result = ask_login(&login, input, output);
    // Told outright: a program being started by another thread may hold a copy
    // for a moment, and then closing this one would not be seen.
    let _ = login.shutdown(std::net::Shutdown::Both);
    result
}

fn ask_login(
    mut login: &UnixStream,
    input: BorrowedFd<'_>,
    output: BorrowedFd<'_>,
) -> io::Result<()> {
    let ends = [input, output];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut rights = SendAncillaryBuffer::new(&mut space);
    if !rights.push(SendAncillaryMessage::ScmRights(&ends)) {
        return Err(io::Error::other("no room for two descriptors"));
    }
    let record = [IoSlice::new(RECORD)];
    if sendmsg(login, &record, &mut rights, SendFlags::NOSIGNAL)? != RECORD.len() {
        return Err(io::Error::other("the login took only a part"));
    }
    login.set_read_timeout(Some(ANSWER_LIMIT))?;
    let mut answer = [0];
    login.read_exact(&mut answer)?;
    if answer[0] == PassphraseAnswer::Busy as u8 {
        return Err(io::Error::other("another prompt is open"));
    }
    if answer[0] != PassphraseAnswer::Started as u8 {
        return Err(io::Error::other("the login refused"));
    }
    // No interest in the pipe but its end, which poll always tells.
    let mut fds = [
        PollFd::new(login, PollFlags::IN | PollFlags::RDHUP),
        PollFd::from_borrowed_fd(input, PollFlags::empty()),
    ];
    loop {
        match poll(&mut fds, None) {
            Ok(_) => return Ok(()),
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
}
