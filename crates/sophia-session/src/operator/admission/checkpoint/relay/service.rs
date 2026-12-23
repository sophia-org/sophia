//! One inherited transport. Only the login parent can start the protected
//! relay. The Session child receives the public pins and private channels.
use super::super::{control, denied, owner, program, protected, protected_object, send_files};
use super::{Peer, Protocol, Purpose, RelayRegistration};
use rustix::{
    fs::{OFlags, fcntl_getfl},
    net::{AddressFamily, SocketFlags, SocketType, socketpair},
    process,
};
use std::{
    fs::File,
    io::{self, Write},
    os::{
        fd::{AsFd, AsRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Instant,
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::operator::admission::checkpoint) struct Profile {
    version: u8,
    uid: u32,
    pub(in crate::operator::admission::checkpoint) gid: u32,
    program: PathBuf,
    sha256: [u8; 32],
    pub(in crate::operator::admission::checkpoint) device_key: [u8; 32],
    pub(in crate::operator::admission::checkpoint) host_key_sha256: [u8; 32],
}

fn header(purpose: Purpose, protocol: Protocol) -> io::Result<[u8; 9]> {
    Ok(match (protocol, purpose) {
        (Protocol::Trial, Purpose::Enroll) => *b"SOPHRP01E",
        (Protocol::Trial, Purpose::Admit) => *b"SOPHRP01A",
        #[cfg(feature = "remote-login")]
        (Protocol::Login, Purpose::Enroll) => *b"SOPHRP02E",
        #[cfg(feature = "remote-login")]
        (Protocol::Login, Purpose::Admit) => *b"SOPHRP02A",
        #[cfg(feature = "remote-login")]
        (Protocol::Delegate, Purpose::Admit) => *b"SOPHRP03A",
        #[cfg(feature = "remote-login")]
        (Protocol::Delegate, Purpose::Enroll) => return Err(denied()),
    })
}

/// Held outside Session. Dropping the guard ends the connection even when
/// the desktop still has a copy of every channel.
#[must_use]
pub struct RelayProcess {
    child: Child,
    sender: OwnedFd,
}

impl Drop for RelayProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl RelayProcess {
    /// The authenticated parent selects the registration and operation.
    /// Transfer only the returned packet socket to its Session child.
    /// Keep the launching thread alive until that Session ends.
    pub fn start(
        profile: File,
        host: File,
        desktop_uid: u32,
        purpose: Purpose,
        transport: UnixStream,
    ) -> io::Result<(Self, OwnedFd)> {
        let p = Self::check_registration(profile, &host, desktop_uid, &transport)?;
        Self::launch(p, host, desktop_uid, purpose, transport, Protocol::Trial)
    }

    pub(in crate::operator::admission::checkpoint) fn check_registration(
        profile: File,
        host: &File,
        desktop_uid: u32,
        transport: &UnixStream,
    ) -> io::Result<Profile> {
        if !process::getuid().is_root() || !process::geteuid().is_root() {
            return Err(denied());
        }
        let p: Profile = protected_object(profile, 8192)?;
        protected(host)?;
        if p.version != 1
            || matches!(p.uid, 0 | u32::MAX)
            || matches!(p.gid, 0 | u32::MAX)
            || matches!(desktop_uid, 0 | u32::MAX)
            || p.uid == desktop_uid
            || p.device_key == [0; 32]
            || p.host_key_sha256 == [0; 32]
            || rustix::net::sockopt::socket_domain(transport)? != AddressFamily::UNIX
            || rustix::net::sockopt::socket_type(transport)? != SocketType::STREAM
            || rustix::net::getpeername(transport)?.is_none()
            || fcntl_getfl(host)?.intersects(OFlags::PATH | OFlags::WRONLY | OFlags::RDWR)
            || !(1..=4096).contains(&host.metadata()?.len())
        {
            return Err(denied());
        }
        Ok(p)
    }

    pub(in crate::operator::admission::checkpoint) fn launch(
        p: Profile,
        host: File,
        desktop_uid: u32,
        purpose: Purpose,
        transport: UnixStream,
        protocol: Protocol,
    ) -> io::Result<(Self, OwnedFd)> {
        program::check_digest(&p.program, p.sha256)?;
        let packet = || {
            socketpair(
                AddressFamily::UNIX,
                SocketType::SEQPACKET,
                SocketFlags::CLOEXEC,
                None,
            )
        };
        let (sender, session) = packet()?;
        let (receipt, report) = packet()?;
        let (control, worker) = UnixStream::pair()?;
        let (mut exchange, remote) = UnixStream::pair()?;
        let mut cmd = Command::new(p.program);
        cmd.current_dir("/")
            .env_clear()
            .env("CONTROL", worker.as_raw_fd().to_string())
            .stdin(OwnedFd::from(remote.try_clone()?))
            .stdout(OwnedFd::from(remote))
            .stderr(Stdio::null())
            .gid(p.gid)
            .uid(p.uid);
        sophia_linux_peer::bind_service_on_exec(&mut cmd);
        sophia_linux_peer::inherit_one_fd_on_exec(&mut cmd, worker.into())?;
        let process = Self {
            child: cmd.spawn()?,
            sender,
        };
        drop(cmd);
        let pins = [
            header(purpose, protocol)?.as_slice(),
            &p.device_key,
            &p.host_key_sha256,
        ]
        .concat();
        exchange.write_all(&pins)?;
        send_files(&control, b"K", &[host.as_fd()])?;
        send_files(&control, b"T", &[transport.as_fd()])?;
        send_files(&control, b"H", &[report.as_fd()])?;
        let packet = [
            pins.as_slice(),
            &process.child.id().to_le_bytes(),
            &p.uid.to_le_bytes(),
            &desktop_uid.to_le_bytes(),
        ]
        .concat();
        send_files(
            &process.sender,
            &packet,
            &[receipt.as_fd(), exchange.as_fd(), control.as_fd()],
        )?;
        Ok((process, session))
    }

    /// Off the owner loop. Accept exactly one transport from the protected
    /// login parent. Neither channel is a permission to serve a stream.
    pub fn receive(
        socket: OwnedFd,
        purpose: Purpose,
        end: Instant,
    ) -> io::Result<(Peer, UnixStream, UnixStream)> {
        Self::receive_for(socket, purpose, end, Protocol::Trial)
    }

    pub(in crate::operator::admission::checkpoint) fn receive_for(
        socket: OwnedFd,
        purpose: Purpose,
        end: Instant,
        protocol: Protocol,
    ) -> io::Result<(Peer, UnixStream, UnixStream)> {
        control::check_parent(&socket)?;
        control::wait(&socket, Some(end), None)?;
        let mut record = [0; 9 + 64 + 12];
        let mut rights = sophia_linux_peer::receive_rights(socket.as_fd(), &mut record)?;
        let uid = process::geteuid();
        if rights.count != 3
            || rights.bytes != record.len()
            || record[..9] != header(purpose, protocol)?
            || uid.is_root()
            || process::getuid() != uid
            || record[81..] != uid.as_raw().to_le_bytes()
            || !owner::quiet(&socket)
        {
            return Err(denied());
        }
        let registration = RelayRegistration {
            pid: u32::from_le_bytes(record[73..77].try_into().unwrap()),
            uid: u32::from_le_bytes(record[77..81].try_into().unwrap()),
            device_key: record[9..41].try_into().unwrap(),
            host_key_sha256: record[41..73].try_into().unwrap(),
        };
        if registration.uid == 0 || registration.uid == uid.as_raw() {
            return Err(denied());
        }
        let mut take = |index: usize| rights.descriptors[index].take().ok_or_else(denied);
        let peer = registration.receive(take(0)?, purpose, end)?;
        let exchange = UnixStream::from(take(1)?);
        let left = end
            .checked_duration_since(Instant::now())
            .ok_or_else(denied)?;
        exchange.set_read_timeout(Some(left))?;
        exchange.set_write_timeout(Some(left))?;
        Ok((peer, exchange, take(2)?.into()))
    }
}
