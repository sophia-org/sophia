//! Private post-PAM entry. One inherited connection and one operation.
//! The launcher, never the desktop, retains the host key and the receipt.
use super::super::remote::{
    pair::{Fresh, Intent},
    registered::{Agent, Selection},
};
use super::*;
mod manager;
mod proof;
mod revocation;
pub use manager::run_remote_manager;
pub use proof::run_remote_agent;
#[cfg(all(test, feature = "operator-trial"))]
#[path = "../../../../tests/support/operator_remote_manager.rs"]
mod tests;
use rustix::{
    event::{PollFd, PollFlags, poll},
    net::{self, sockopt},
    process,
};
use std::{net::Shutdown, os::unix::process::CommandExt, process::Command};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    uid: u32,
    gid: u32,
    user: String,
    owner: NonZeroU64,
    authority: NonZeroU64,
    args: Vec<String>,
    environment: Vec<(String, String)>,
    device: NonZeroU64,
    expires_unix: u64,
    lease_ms: NonZeroU64,
    agent: Option<Agent>,
}

impl Profile {
    fn selection(&self, service: &relay::ServiceProfile) -> Selection {
        Selection {
            device: self.device,
            device_key: service.device_key,
            host_key_sha256: service.host_key_sha256,
            expires_unix: self.expires_unix,
            lease_ms: self.lease_ms,
            agent: self.agent,
        }
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    version: u8,
    uid: u32,
    user: String,
    selection: Selection,
    resume: bool,
}

/// No path, environment variable or client message can select a registration.
pub fn run_remote_login(manager: OwnedFd) -> io::Result<()> {
    launch(manager, |p| {
        let mut child = session_command(p)?;
        crate::live_session::login::bind_child(&mut child, p.uid, &p.user).map_err(|_| denied())?;
        sophia_linux_peer::bind_login_on_exec(&mut child);
        Ok(child)
    })
}

fn session_command(p: &Profile) -> io::Result<Command> {
    // Session re-execs its own binary for metadata and GPU helpers.
    let executable = std::env::current_exe()?.with_file_name("sophia");
    program::protected_executable(&executable)?;
    let mut child = Command::new(executable);
    child
        .current_dir("/")
        .env_clear()
        .envs(p.environment.iter().map(|(k, v)| (k, v)))
        .gid(p.gid)
        .uid(p.uid)
        .arg("_remote-session")
        .args(&p.args);
    Ok(child)
}

fn launch(
    manager: OwnedFd,
    command: impl FnOnce(&Profile) -> io::Result<Command>,
) -> io::Result<()> {
    if !process::getuid().is_root() || !process::geteuid().is_root() {
        return Err(denied());
    }
    process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
    control::check_parent(&manager)?;
    let guard = sophia_linux_peer::socket_peer_pidfd(manager.as_fd())?;
    let end = Instant::now() + Duration::from_millis(CHALLENGE_MSEC);
    let ([profile, policies, receipts, keyboard], mode) =
        control::packet(&manager, &guard, end, b"SOPHRM01")?;
    let p: Profile = protected_object(profile.into(), 65536)?;
    let ([relay, host, transport], signer, intent) = match (p.version, p.agent) {
        (1, None) => {
            let (files, intent) = control::packet(&manager, &guard, end, b"SOPHRT01")?;
            (files, None, intent)
        }
        (2, Some(agent)) => {
            let ([relay, host, transport, signer], intent) =
                control::packet(&manager, &guard, end, b"SOPHRT02")?;
            agent.executable()?;
            ([relay, host, transport], Some(signer), intent)
        }
        _ => return Err(denied()),
    };
    let purpose = match mode {
        b'E' => Purpose::Enroll,
        b'A' => Purpose::Admit,
        _ => return Err(denied()),
    };
    if mode != intent
        || !owner::quiet(&manager)
        || matches!(p.gid, 0 | u32::MAX)
        || p.user.is_empty()
        || p.user.len() > 64
        || !p
            .user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || p.args.iter().any(|arg| arg.contains('\0'))
        || p.environment
            .iter()
            .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
    {
        return Err(denied());
    }
    let (host, keyboard, transport) = (
        File::from(host),
        File::from(keyboard),
        UnixStream::from(transport),
    );
    keyboard_directory(&keyboard)?;
    let service = RelayProcess::check_registration(relay.into(), &host, p.uid, &transport)?;
    if service.gid == p.gid {
        return Err(denied());
    }
    let settings = Settings {
        version: p.version,
        uid: p.uid,
        user: p.user.clone(),
        resume: purpose == Purpose::Admit,
        selection: p.selection(&service),
    };
    let receipts = File::from(receipts);
    let revoked = revocation::watch(&receipts, &settings.selection)?;
    if let Some(signer) = &signer {
        proof::register(
            signer,
            Intent {
                selection: settings.selection,
                resume: settings.resume,
            },
            end,
        )?;
    }
    let command = command(&p)?;
    let (mut control, child) = UnixStream::pair()?;
    let packet = serde_json::to_vec(&settings)?;
    if packet.len() > owner::MAX_FRAME || control.write(&packet)? != packet.len() {
        return Err(denied());
    }
    OperatorCommands::check_peer(&guard)?;
    if !owner::quiet(&manager) || Instant::now() >= end {
        return Err(denied());
    }
    let scope = CheckpointScope {
        owner: p.owner,
        authority: p.authority,
        desktop: Desktop::RemoteOnly,
    };
    let policies = File::from(policies);
    let (custody, file) = if settings.resume {
        scope.resume(&policies, &receipts)?
    } else {
        scope.create(&policies, &receipts)?
    };
    let custody = custody.with_owner_keyboard(keyboard)?;
    std::thread::scope(|threads| {
        // The thread which launches the relay owns it until termination.
        // A lost manager, child or transport ends only the remote operation.
        let relay = threads.spawn(|| -> io::Result<()> {
            let _manager = EndConnection(&control);
            wait_for_child(&control, &manager, &guard, &revoked)?;
            let mut byte = [0; 2];
            if sophia_linux_peer::recv_plain(control.as_fd(), &mut byte, false)? != 1
                || byte[0] != mode
                || !owner::quiet(&control)
            {
                return Err(denied());
            }
            let protocol = relay::Protocol::login(purpose, signer.is_some());
            let (_relay, fd) =
                RelayProcess::launch(service, host, p.uid, purpose, transport, protocol)?;
            let mut files = vec![fd.as_fd()];
            if let Some(s) = &signer {
                control::send(s, &[mode])?;
                files.push(s.as_fd());
            }
            send_files(&control, &[mode], &files)?;
            drop(signer);
            drop(fd);
            wait_for_child(&control, &manager, &guard, &revoked)
        });
        let result = custody.run_session(file, &child, command);
        let _ = control.shutdown(Shutdown::Both);
        let _ = relay.join();
        result
    })
}

struct EndConnection<'a>(&'a UnixStream);

impl Drop for EndConnection<'_> {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl RelayProcess {
    pub(crate) fn from_parent(
        channel: &UnixStream,
        purpose: Purpose,
        end: Instant,
        agent: bool,
    ) -> io::Result<(Peer, UnixStream, UnixStream, Option<OwnedFd>)> {
        control::wait(channel, Some(end), None)?;
        let mut packet = [0; 2];
        let mut rights = sophia_linux_peer::receive_rights(channel.as_fd(), &mut packet)?;
        let mode = if purpose == Purpose::Enroll {
            b'E'
        } else {
            b'A'
        };
        if rights.bytes != 1
            || packet[0] != mode
            || rights.count != 1 + usize::from(agent)
            || !owner::quiet(channel)
        {
            return Err(denied());
        }
        let (peer, wire, service) = Self::receive_for(
            rights.descriptors[0].take().ok_or_else(denied)?,
            purpose,
            end,
            relay::Protocol::login(purpose, agent),
        )?;
        Ok((peer, wire, service, rights.descriptors[1].take()))
    }
}

fn wait_for_child(
    control: &UnixStream,
    manager: &OwnedFd,
    guard: &OwnedFd,
    revoked: &OwnedFd,
) -> io::Result<()> {
    let mut fds = [
        PollFd::new(control, PollFlags::IN | PollFlags::RDHUP),
        PollFd::new(manager, PollFlags::IN | PollFlags::RDHUP),
        PollFd::new(guard, PollFlags::IN),
        PollFd::new(revoked, PollFlags::IN),
    ];
    loop {
        match poll(&mut fds, None) {
            Err(rustix::io::Errno::INTR) => continue,
            Ok(1) if fds[0].revents() == PollFlags::IN => return Ok(()),
            _ => return Err(denied()),
        }
    }
}

impl Agent {
    pub(crate) fn executable(self) -> io::Result<std::path::PathBuf> {
        let path = std::env::current_exe()?.with_file_name("sophia-remote-agent");
        program::check_digest(&path, self.sha256)?;
        Ok(path)
    }
}

pub(crate) struct RemoteStartup {
    handoff: SessionHandoff,
    pub user: String,
    pub selection: Selection,
}

impl RemoteStartup {
    pub(crate) fn receive(input: OwnedFd) -> io::Result<Self> {
        let parent = process::getppid().ok_or_else(denied)?;
        let uid = process::getuid();
        if uid.is_root() || uid != process::geteuid() || process::getgid() != process::getegid() {
            return Err(denied());
        }
        process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
        let check = |c: &UnixStream| -> io::Result<()> {
            if sockopt::socket_type(c)? != net::SocketType::STREAM
                || !c.local_addr()?.is_unnamed()
                || !c.peer_addr()?.is_unnamed()
                || sophia_linux_peer::socket_peer_uid(c.as_fd(), parent.as_raw_pid() as u32)? != 0
            {
                return Err(denied());
            }
            Ok(())
        };
        let channel = UnixStream::from(input);
        check(&channel)?;
        let handoff = SessionHandoff::receive(channel)?;
        check(&handoff.console)?;
        let mut packet = [0; owner::MAX_FRAME + 1];
        let n = sophia_linux_peer::recv_plain(handoff.console.as_fd(), &mut packet, false)?;
        if handoff.keyboard.is_none()
            || handoff.instructions.is_some()
            || !handoff.signers.is_empty()
            || packet[0] != b'{'
            || n > owner::MAX_FRAME
            || !owner::quiet(&handoff.console)
        {
            return Err(denied());
        }
        let settings: Settings = serde_json::from_slice(&packet[..n])?;
        if settings.version != 1 + u8::from(settings.selection.agent.is_some())
            || settings.resume != handoff.resumed()
            || settings.uid != uid.as_raw()
            || process::getppid() != Some(parent)
        {
            return Err(denied());
        }
        settings.selection.validate()?;
        Ok(Self {
            handoff,
            user: settings.user,
            selection: settings.selection,
        })
    }

    pub(crate) fn open(
        self,
        launches: &LaunchCoordinator,
    ) -> io::Result<(AuthenticatedSeat, File, UnixStream)> {
        let h = self.handoff;
        let mut seat = AuthenticatedSeat::open_checkpoint(
            Desktop::RemoteOnly,
            launches,
            h.policy,
            h.expected,
        )?;
        seat.return_receipt = Some(h.channel);
        Ok((seat, h.keyboard.ok_or_else(denied)?, h.console))
    }

    pub(crate) fn resume(&self) -> bool {
        self.handoff.resumed()
    }
}
