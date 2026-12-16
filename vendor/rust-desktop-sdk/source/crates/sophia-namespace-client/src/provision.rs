//! Blocking local provisioning for a protected issuer. Call on a worker.
//! The grant owns its relay stream. A tool must keep the stream open.
//! Closing one issuer descriptor leaves other holders' rights unchanged.
use crate::Namespace;
use rustix::net::{SendFlags, send};
use serde::{Deserialize, Serialize};
use sophia_9p_client::{
    pipeline::{Pipeline, PipelineError, PipelineLimits, Reply},
    records::Fid,
};
use std::{
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    time::{Duration, Instant},
};

pub const ISSUER_ENV: &str = "SOPHIA_GRANT_ISSUER_FD";
const API:&[u8]=b"sophia_provision_v1\ntransport=9P2000.L\nticket_bytes=32\nrequest=issue,renew,revoke,revoke-all,list\n";
#[derive(Debug, Clone, Copy)]
pub enum Request<'a> {
    Issue(&'a str),
    Renew(u64),
    Revoke(u64),
    Reset,
    List,
}
#[derive(Debug)]
pub enum Error {
    Denied,
    Unknown,
    Unavailable,
    Invalid,
    Wire(PipelineError),
    Io(std::io::Error),
}
impl From<PipelineError> for Error {
    fn from(e: PipelineError) -> Self {
        Self::Wire(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub grant: u64,
    pub recipe: String,
    pub lifetime: u64,
}
#[derive(Debug)]
pub enum ResultRecord {
    Granted {
        grant: u64,
        directory: PathBuf,
        lifetime: u64,
        relay: UnixStream,
    },
    List(Vec<Entry>),
    Done,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    status: String,
    grant: Option<u64>,
    directory: Option<String>,
    lifetime: Option<u64>,
    grants: Option<Vec<Entry>>,
}

fn valid(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}
fn decode(bytes: &[u8], request: Request<'_>, relay: UnixStream) -> Result<ResultRecord, Error> {
    let r: Record = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    if r.version != 1 || serde_json::to_vec(&r).map_err(|_| Error::Invalid)? != bytes {
        return Err(Error::Invalid);
    }
    match (
        r.status.as_str(),
        request,
        r.grant,
        r.directory,
        r.lifetime,
        r.grants,
    ) {
        ("granted", Request::Issue(_), Some(grant), Some(path), Some(lifetime), None)
            if grant > 0
                && lifetime > 0
                && path.starts_with('/')
                && path.len() < 4096
                && !path.contains('\0') =>
        {
            Ok(ResultRecord::Granted {
                grant,
                directory: path.into(),
                lifetime,
                relay,
            })
        }
        ("done", Request::List, None, None, None, Some(rows))
            if rows.len() <= 16 && rows.iter().all(|row| row.grant > 0 && valid(&row.recipe)) =>
        {
            Ok(ResultRecord::List(rows))
        }
        (
            "done",
            Request::Renew(_) | Request::Revoke(_) | Request::Reset,
            None,
            None,
            None,
            None,
        ) => Ok(ResultRecord::Done),
        ("denied", _, None, None, None, None) => Err(Error::Denied),
        ("unknown", _, None, None, None, None) => Err(Error::Unknown),
        ("unavailable", _, None, None, None, None) => Err(Error::Unavailable),
        _ => Err(Error::Invalid),
    }
}

struct Wire {
    p: Pipeline,
    end: Instant,
    root: Fid,
}
impl Wire {
    fn open(&mut self, name: &[u8], flags: u32) -> Result<Fid, Error> {
        let (tag, fid) = self.p.walk(self.root, &[name])?;
        if !matches!(self.p.wait(tag,self.end)?,Reply::Walk(ref q) if q.len()==1) {
            return Err(Error::Invalid);
        }
        let tag = self.p.lopen(fid, flags)?;
        if !matches!(self.p.wait(tag, self.end)?, Reply::Lopen { .. }) {
            return Err(Error::Invalid);
        }
        Ok(fid)
    }
    fn read(&mut self, name: &[u8], limit: u32) -> Result<Vec<u8>, Error> {
        let fid = self.open(name, 0)?;
        loop {
            if Instant::now() >= self.end {
                return Err(Error::Unavailable);
            }
            let tag = self.p.read(fid, 0, limit + 1)?;
            match self.p.wait(tag, self.end)? {
                Reply::Read(b) if b.len() <= limit as usize => return Ok(b),
                Reply::Error(e) if e.0 == 11 && name == b"result" => {
                    std::thread::sleep(Duration::from_millis(2))
                }
                _ => return Err(Error::Invalid),
            }
        }
    }
}

impl Namespace {
    /// Consume the issuer even on failure. No automatic replay on lost results.
    pub fn provision(&self, issuer: OwnedFd, request: Request<'_>) -> Result<ResultRecord, Error> {
        self.exchange(issuer, request)
    }
    /// Keep the issuer for subsequent operations.
    pub fn provision_borrowed(
        &self,
        issuer: BorrowedFd<'_>,
        request: Request<'_>,
    ) -> Result<ResultRecord, Error> {
        self.exchange(issuer, request)
    }
    fn exchange(&self, issuer: impl AsFd, request: Request<'_>) -> Result<ResultRecord, Error> {
        let (op, code, recipe, grant) = match request {
            Request::Issue(s) if valid(s) => ("issue", 1u32, Some(s), None),
            Request::Renew(g) if g > 0 => ("renew", 2, None, Some(g)),
            Request::Revoke(g) if g > 0 => ("revoke", 3, None, Some(g)),
            Request::Reset => ("revoke-all", 4, None, None),
            Request::List => ("list", 5, None, None),
            _ => return Err(Error::Invalid),
        };
        let end = Instant::now() + Duration::from_secs(5);
        let stream = self.connect_path("provision")?;
        let mut p = Pipeline::over(
            stream.try_clone()?,
            PipelineLimits::default(),
            end.saturating_duration_since(Instant::now()),
        )?;
        let (tag, root) = p.attach(b"", b"sophia-provision-v1")?;
        if !matches!(p.wait(tag, end)?, Reply::Attach(_)) {
            return Err(Error::Invalid);
        }
        let mut wire = Wire { p, end, root };
        if wire.read(b"api", API.len() as u32)? != API {
            return Err(Error::Invalid);
        }
        let fid = wire.open(b"request", 1)?;
        let data = serde_json::json!({"version":1,"operation":op,"recipe":recipe,"grant":grant})
            .to_string();
        let tag = wire.p.write(fid, 0, data.as_bytes())?;
        if !matches!(wire.p.wait(tag,end)?,Reply::Write(n) if n as usize==data.len()) {
            return Err(Error::Invalid);
        }
        let ticket = wire.read(b"ticket", 32)?;
        if ticket.len() != 32 {
            return Err(Error::Invalid);
        }
        let mut d = Vec::with_capacity(112);
        d.extend(1u32.to_le_bytes());
        d.extend(code.to_le_bytes());
        d.extend(ticket);
        d.extend(grant.unwrap_or(0).to_le_bytes());
        d.extend(recipe.unwrap_or("").as_bytes());
        if Instant::now() >= end
            || send(
                issuer.as_fd(),
                &d,
                SendFlags::NOSIGNAL | SendFlags::DONTWAIT,
            ) != Ok(d.len())
        {
            return Err(Error::Unavailable);
        }
        drop(issuer);
        let result = wire.read(b"result", 16384)?;
        drop(wire);
        decode(&result, request, stream)
    }
}

#[cfg(test)]
#[path = "../tests/support/provision.rs"]
mod tests;
