//! Startup and private provisioning for a supervised operator.
use crate::launch_authentication::{
    LaunchCoordinator, LaunchPolicy, Phase, Registration, WorkerAuthority,
};
use sophia_runtime::{
    ProcessLaunchSpec, ProcessSupervisor, ProtectionDomainSpec, ProtectionPath,
    SupervisedProcessKind,
};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

pub(super) const WAIT: Duration = Duration::from_secs(10);

pub(super) fn check_time(deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::ErrorKind::TimedOut.into());
    }
    std::thread::sleep(Duration::from_millis(1));
    Ok(())
}

fn launch_error(e: crate::launch_authentication::Error) -> io::Error {
    io::Error::other(format!("operator launch: {e:?}"))
}

pub(super) fn protected_process(
    launches: &mut LaunchCoordinator,
    policy: LaunchPolicy,
    spec: ProcessLaunchSpec,
) -> io::Result<(Registration, ProcessSupervisor, WorkerAuthority)> {
    let deadline = Instant::now() + WAIT;
    let r = launches
        .reserve(policy, Instant::now())
        .map_err(launch_error)?;
    let result = (|| {
        while launches.phase(r) != Some(Phase::Ready) {
            check_time(deadline)?;
            launches.poll(Instant::now()).map_err(launch_error)?;
        }
        let mut child = ProcessSupervisor::new(SupervisedProcessKind::NamespaceClient, spec);
        let channel = launches
            .take_channel(r, Instant::now())
            .map_err(launch_error)?;
        child
            .start_with_launch_channel(channel)
            .map_err(io::Error::other)?;
        while !launches
            .activate(r, &mut child, Instant::now())
            .map_err(launch_error)?
        {
            check_time(deadline)?;
            launches.poll(Instant::now()).map_err(launch_error)?;
        }
        let worker = launches
            .worker_authority(r, &mut child, Instant::now())
            .map_err(launch_error)?;
        Ok((r, child, worker))
    })();
    if result.is_err() {
        let _ = launches.revoke(r, Instant::now());
    }
    result
}

pub(super) fn launch(
    launches: &mut LaunchCoordinator,
    policy: LaunchPolicy,
    domain: ProtectionDomainSpec,
    spec: ProcessLaunchSpec,
    offers: bool,
    directory_in_client: &str,
) -> io::Result<(
    Registration,
    ProcessSupervisor,
    WorkerAuthority,
    UnixStream,
    Option<UnixStream>,
)> {
    let directory = std::env::temp_dir().join(format!(
        "operator-{}-{}",
        std::process::id(),
        policy.principal
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
    let socket = directory.join("owner");
    let result = (|| {
        let listener = UnixListener::bind(&socket)?;
        listener.set_nonblocking(true)?;
        let domain = domain
            .path(ProtectionPath::read_only_at(
                &directory,
                directory_in_client,
            ))
            .map_err(io::Error::other)?;
        let (registration, mut supervisor, worker) = protected_process(
            launches,
            policy,
            spec.stdin_null().protection_domain(domain),
        )?;
        let deadline = Instant::now() + WAIT;
        let mut accept = || loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let peer = rustix::net::sockopt::socket_peercred(&stream)?;
                    if peer.uid != rustix::process::geteuid()
                        || supervisor
                            .protection_evidence()
                            .is_none_or(|e| e.peer_pid != peer.pid.as_raw_pid() as u32)
                    {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    return bounded(stream);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    check_time(deadline)?;
                    if supervisor.poll().map_err(io::Error::other)?.is_some() {
                        return Err(io::ErrorKind::BrokenPipe.into());
                    }
                }
                Err(e) => return Err(e),
            }
        };
        // Both connections must belong to this launch, under the same deadline.
        let accepted = accept().and_then(|first| Ok((first, offers.then(accept).transpose()?)));
        if accepted.is_err() {
            let _ = launches.revoke(registration, Instant::now());
        }
        let (stream, producer) = accepted?;
        Ok((registration, supervisor, worker, stream, producer))
    })();
    let _ = std::fs::remove_file(socket);
    let _ = std::fs::remove_dir(directory);
    result
}

pub(super) fn bounded(stream: UnixStream) -> io::Result<UnixStream> {
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    Ok(stream)
}

pub(super) fn send_stream(wire: &UnixStream, tag: u8, stream: UnixStream) -> io::Result<()> {
    send_stream_with_flags(wire, tag, stream, rustix::net::SendFlags::empty())
}

pub(crate) fn send_stream_with_flags(
    wire: &UnixStream,
    tag: u8,
    stream: UnixStream,
    flags: rustix::net::SendFlags,
) -> io::Result<()> {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let rights = [stream.as_fd()];
    if !control.push(SendAncillaryMessage::ScmRights(&rights))
        || sendmsg(
            wire,
            &[io::IoSlice::new(&[tag])],
            &mut control,
            SendFlags::NOSIGNAL | flags,
        )? != 1
    {
        return Err(io::ErrorKind::WriteZero.into());
    }
    Ok(())
}
