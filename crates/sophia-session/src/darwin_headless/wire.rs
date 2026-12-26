//! Client side of the private status barrier, shared by the fixed producers.
//! Contains no Session policy, registration or rendering state.
use sophia_9p_client::{
    pipeline::{Pipeline, Reply},
    records::Fid,
};
use sophia_launch_client::{Authenticated, Client};
use std::{
    io,
    time::{Duration, Instant},
};

pub(super) const USER: &[u8] = b"diagnostic";
pub(super) const TREE: &[u8] = b"headless";
pub(super) const TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const CONTENT: &[u8] = b"ready\n";

pub(super) fn error(e: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{e:?}"))
}

pub(super) fn require(ok: bool, reason: &'static str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(reason))
    }
}

pub(super) fn authenticate(mut client: Client) -> io::Result<Authenticated> {
    while !client.ready() {
        client.poll().map_err(error)?;
        if !client.ready() {
            client.wait_for_io(TIMEOUT).map_err(error)?;
        }
    }
    client.into_authenticated().map_err(error)
}

pub(super) fn open(auth: &mut Authenticated, name: &[u8], flags: u32) -> io::Result<Fid> {
    let pipe = &mut auth.role;
    let end = Instant::now() + TIMEOUT;
    let (tag, fid) = pipe.walk(auth.root, &[name]).map_err(error)?;
    require(
        matches!(pipe.wait(tag, end), Ok(Reply::Walk(ref qids)) if qids.len() == 1),
        "walk",
    )?;
    let tag = pipe.lopen(fid, flags).map_err(error)?;
    require(
        matches!(pipe.wait(tag, end), Ok(Reply::Lopen { .. })),
        "open",
    )?;
    Ok(fid)
}

pub(super) fn acknowledge(
    pipe: &mut Pipeline,
    fid: Fid,
    offset: u64,
    stale: Option<u64>,
) -> io::Result<()> {
    let end = Instant::now() + TIMEOUT;
    if let Some(previous) = stale {
        let old = pipe.read(fid, previous, 64).map_err(error)?;
        require(
            matches!(pipe.wait(old, end), Ok(Reply::Error(errno)) if sophia_9p::Errno(errno.0) == sophia_9p::Errno::EINVAL),
            "status accepted previous ring epoch",
        )?;
    }
    let tag = pipe.read(fid, offset, 64).map_err(error)?;
    require(
        matches!(pipe.wait(tag, end), Ok(Reply::Read(ref data)) if data == CONTENT),
        "status",
    )
}

pub(super) fn withdrawn(pipe: &mut Pipeline, fid: Fid, exit: bool) -> io::Result<()> {
    let tag = pipe.read(fid, 0, 64).map_err(error)?;
    let reply = pipe.wait(tag, Instant::now() + TIMEOUT).map_err(error)?;
    if exit {
        return require(
            matches!(reply, Reply::Read(data) if data.is_empty()),
            "exit handshake",
        );
    }
    require(
        matches!(reply, Reply::Error(errno) if matches!(sophia_9p::Errno(errno.0), sophia_9p::Errno::ESTALE | sophia_9p::Errno::EACCES)),
        "read after withdrawal",
    )
}
