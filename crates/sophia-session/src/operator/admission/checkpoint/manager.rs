//! Private, post-PAM launcher. The login manager supplies open capabilities
//! from outside the account and stays connected for the whole login.
use super::*;
use rustix::{
    event::{PollFd, PollFlags, poll},
    net::{self, sockopt},
    process,
};
use std::{net::Shutdown, path::PathBuf, process::Command};
mod supervisor;
pub use supervisor::{AssistantStartup, AssistantSupervisor};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    uid: u32,
    gid: u32,
    user: String,
    owner: NonZeroU64,
    authority: NonZeroU64,
    session: PathBuf,
    args: Vec<String>,
    environment: Vec<(String, String)>,
    agent: NonZeroU64,
    principal: NonZeroU64,
    audience: NonZeroU64,
    program: PathBuf,
    sha256: [u8; 32],
    button_lease_ms: Option<NonZeroU64>,
}

impl Profile {
    fn command(&self) -> io::Result<Command> {
        if self.version != 1
            || self.args.iter().any(|s| s.contains('\0'))
            || self
                .environment
                .iter()
                .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
        {
            return Err(denied());
        }
        AssistantLogin::command(
            &self.session,
            self.uid,
            self.gid,
            &self.user,
            &self.environment,
            &self.args,
        )
    }
}

fn packet<const N: usize>(
    manager: &OwnedFd,
    peer: &OwnedFd,
    end: Instant,
    magic: &[u8; 8],
) -> io::Result<([OwnedFd; N], u8)> {
    control::wait(manager, Some(end), Some(peer))?;
    let mut header = [0; 9];
    let rights = sophia_linux_peer::receive_rights(manager.as_fd(), &mut header)?;
    if rights.bytes != header.len() || rights.count != N || &header[..8] != magic {
        return Err(denied());
    }
    let descriptors = rights.descriptors.into_iter().flatten().collect::<Vec<_>>();
    Ok((descriptors.try_into().map_err(|_| denied())?, header[8]))
}

/// Entry for sophia-assistant-login only. Never accept this channel from
/// the desktop account. The creator must still be the process's root parent.
pub fn run_assistant_login(manager: OwnedFd) -> io::Result<()> {
    launch(manager, Profile::command)
}

fn check_parent(channel: &OwnedFd) -> io::Result<()> {
    control::check_pair(channel)?;
    let caller = sockopt::socket_peercred(channel)?;
    if !caller.uid.is_root() || Some(caller.pid) != process::getppid() {
        return Err(denied());
    }
    Ok(())
}

fn launch(
    manager: OwnedFd,
    command: impl FnOnce(&Profile) -> io::Result<Command>,
) -> io::Result<()> {
    if !process::getuid().is_root() || !process::geteuid().is_root() {
        return Err(denied());
    }
    process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
    check_parent(&manager)?;
    let peer = sophia_linux_peer::socket_peer_pidfd(manager.as_fd())?;
    let deadline = Instant::now() + Duration::from_millis(CHALLENGE_MSEC);
    let ([profile, policies, receipts, keyboard], mode) =
        packet(&manager, &peer, deadline, b"SOPHLM01")?;
    let (signer, selection) = match mode {
        1 | 3 | 4 => {
            let ([signer, selection], tag) = packet(&manager, &peer, deadline, b"SOPHLS01")?;
            if tag != mode {
                return Err(denied());
            }
            (signer, Some(File::from(selection)))
        }
        2 => {
            let ([signer], tag) = packet(&manager, &peer, deadline, b"SOPHLS01")?;
            if tag != mode {
                return Err(denied());
            }
            (signer, None)
        }
        _ => return Err(denied()),
    };
    // Check the registered login before consuming a clean receipt.
    let profile: Profile = protected_object(profile.into(), 65536)?;
    let button = profile.button_lease_ms;
    if button.is_some_and(|lease| Duration::from_millis(lease.get()) > MAX_LEASE) {
        return Err(denied());
    }
    let command = command(&profile)?;
    let scope = CheckpointScope {
        desktop: Desktop::Personal,
        owner: profile.owner,
        authority: profile.authority,
    };
    let registration = AssistantRegistration {
        agent: profile.agent,
        source: EnrollmentSource::Launch {
            principal: profile.principal.get(),
            namespace: 2,
            audience: profile.audience.get(),
        },
        program: profile.program,
        sha256: profile.sha256,
    };
    let keyboard = File::from(keyboard);
    keyboard_directory(&keyboard)?;
    control::check_pair(&signer)?;
    OperatorCommands::check_peer(&peer)?;
    if !owner::quiet(&manager) || Instant::now() >= deadline {
        return Err(denied());
    }
    let (policies, receipts) = (File::from(policies), File::from(receipts));
    let (mut custodian, file) = if mode == 1 {
        scope.create(&policies, &receipts)?
    } else {
        scope.resume(&policies, &receipts)?
    };
    // An owner can log out without enrolling. Never use the initial
    // selection to replace an enrollment, withdrawal or retired key.
    let pending = if mode == 4 {
        let snapshot = custodian.restored_snapshot()?;
        snapshot.records.is_empty() && snapshot.retired.is_empty()
    } else {
        true
    };
    if pending && let Some(selection) = selection {
        custodian.select_assistant(selection)?;
    }
    custodian.assistant_button = button.is_some();
    let (login, owner) = custodian.prepare_login(file, keyboard, registration, signer, deadline)?;
    login.run_managed(command, owner, manager, peer, deadline, button)
}

impl AssistantLogin {
    #[cfg(test)]
    pub(crate) fn with_test_seat(manager: OwnedFd, seat: Command) -> io::Result<()> {
        launch(manager, |_| Ok(seat))
    }

    fn run_managed(
        self,
        command: Command,
        owner: AssistantOwner,
        manager: OwnedFd,
        peer: OwnedFd,
        deadline: Instant,
        button: Option<NonZeroU64>,
    ) -> io::Result<()> {
        let console = self.console.try_clone()?;
        std::thread::scope(|threads| {
            // Interrupt even a review currently waiting for a gesture. The
            // Session may still shut down normally and save its checkpoint.
            threads.spawn(|| {
                let mut fds = [
                    PollFd::new(
                        &manager,
                        if button.is_some() {
                            PollFlags::IN | PollFlags::RDHUP
                        } else {
                            PollFlags::RDHUP
                        },
                    ),
                    PollFd::new(&peer, PollFlags::IN),
                ];
                while matches!(poll(&mut fds, None), Err(rustix::io::Errno::INTR)) {}
                let _ = console.shutdown(Shutdown::Both);
                let _ = net::shutdown(&manager, net::Shutdown::Both);
            });
            threads.spawn(|| {
                if serve(owner, &manager, &peer, deadline, button).is_err() {
                    let _ = net::shutdown(&manager, net::Shutdown::Both);
                }
            });
            let result = self.run_prepared(command);
            let _ = net::shutdown(&manager, net::Shutdown::Both);
            result
        })
    }
}

fn serve(
    mut owner: AssistantOwner,
    manager: &OwnedFd,
    peer: &OwnedFd,
    deadline: Instant,
    button: Option<NonZeroU64>,
) -> io::Result<()> {
    owner.start(deadline)?;
    control::send(manager, b"R")?;
    if let Some(lease) = button {
        loop {
            let kind = owner.signer.button_request(manager)?;
            let end = Instant::now() + Duration::from_millis(CHALLENGE_MSEC);
            match kind {
                1 => owner.enroll(SignerInstruction::Enroll, end)?,
                2 => owner.invoke(lease.get(), Decision::ApproveOnce, end)?,
                3 => owner.enroll(SignerInstruction::ReapproveCatalog, end)?,
                control::STANDING_ONLY => {
                    owner.invoke(lease.get(), Decision::InvokeStandingAssistant, end)?
                }
                _ => return Err(denied()),
            };
        }
    }
    for sequence in 1..=u64::MAX {
        control::wait(manager, None, Some(peer))?;
        let mut packet = [0; 25];
        if sophia_linux_peer::recv_plain(manager.as_fd(), &mut packet, false)? != packet.len()
            || !owner::quiet(manager)
        {
            return Err(denied());
        }
        let now = Instant::now();
        let (op, standing, left) = SignerInstruction::decode_session(packet, sequence)?;
        let result = if left.is_zero() {
            None
        } else {
            match op {
                SignerInstruction::Admit { lease_ms } => {
                    let decision = if standing {
                        Decision::InvokeStandingAssistant
                    } else {
                        Decision::ApproveOnce
                    };
                    owner.invoke(lease_ms, decision, now + left)?
                }
                _ => owner.enroll(op, now + left)?,
            }
        };
        control::send(manager, if result.is_some() { b"Y" } else { b"N" })?;
    }
    Err(denied())
}
