//! Refusal and lifecycle checks for this private diagnostic.
use super::*;
use crate::launch_authentication::WorkerAuthority;
use sophia_linux_peer::DarwinProcess;
use sophia_runtime::LaunchChannel;

pub(super) fn mismatches(
    session: &mut Session,
    registry: &Arc<Mutex<NamespaceRegistry>>,
    ns: NamespaceId,
    reg: Registration,
    child: &mut ProcessSupervisor,
    worker: &WorkerAuthority,
) -> io::Result<()> {
    let (_, wrong) = LaunchChannel::reserve(reg.launch_generation())?;
    require(
        !child.has_live_launch(&wrong.reservation(), ProtectionDomainRole::NamespaceClient)?,
        "accepted another reservation",
    )?;
    require(
        session
            .launches
            .worker_authority_for_audience(reg, AUDIENCE + 1, child, Instant::now())
            .is_err(),
        "accepted another audience",
    )?;
    let other = registry
        .lock()
        .map_err(error)?
        .create_namespace(NamespaceProfile::ClassicShared, NamespaceCapabilities::NONE)
        .id;
    let mut policy = grant(ns, reg);
    policy.audience += 1;
    let mut principal = grant(ns, reg);
    principal.principal += 1;
    let mut generation = grant(ns, reg);
    generation.launch_generation += 1;
    for bad in [grant(other, reg), policy, principal, generation] {
        let bad = registry
            .lock()
            .map_err(error)?
            .own_endpoint_grant(bad)
            .map_err(error)?;
        let lease = bad.lease();
        require(
            matches!(
                session.launches.endpoint().bind_grant(
                    worker.clone(),
                    lease.clone(),
                    lease.endpoint(),
                    USER.to_vec(),
                    TREE.to_vec()
                ),
                Err(sophia_9p::Errno::EACCES)
            ),
            "mismatched grant",
        )?;
    }
    let good = registry
        .lock()
        .map_err(error)?
        .own_endpoint_grant(grant(ns, reg))
        .map_err(error)?;
    let lease = good.lease();
    let factory = session
        .launches
        .endpoint()
        .bind_grant(
            worker.clone(),
            lease.clone(),
            lease.endpoint(),
            USER.to_vec(),
            TREE.to_vec(),
        )
        .map_err(error)?;
    // The parent has the same uid as the child, but a distinct task token.
    let (other, _peer) = UnixStream::pair()?;
    let mut denied = Server::new(
        AuthenticatedFiles::pending(files::Status::default()),
        limits(),
    )?;
    require(
        matches!(
            factory.adopt_darwin(&mut denied, other),
            Err(sophia_9p::Errno::EACCES)
        ),
        "foreign task",
    )?;
    require(!denied.export().admitted(), "foreign admission")?;
    Ok(())
}

pub(super) fn wait_exit(child: &mut ProcessSupervisor, deadline: Instant) -> io::Result<()> {
    let mut fds = [PollFd::new(child.exit_event(), PollFlags::IN)];
    require(
        sophia_wake::wait(&mut fds, Some(deadline))? && fds[0].revents().contains(PollFlags::IN),
        "missing NOTE_EXIT",
    )?;
    require(child.try_wait()?.is_some_and(|s| s.success()), "child exit")?;
    Ok(())
}

pub(super) fn wrong_channel(
    session: &mut Session,
    child: &mut ProcessSupervisor,
    reg: Registration,
) -> io::Result<()> {
    loop {
        session.turn()?;
        require(
            !session.role.export().admitted() && session.role.export().files().reads == 0,
            "admission without relay",
        )?;
        if let Some(status) = child.try_wait()? {
            require(status.success(), "child did not reject missing proof")?;
            break;
        }
        session.wait(Some(child))?;
    }
    if session.launches.phase(reg).is_some() {
        session
            .launches
            .revoke(reg, Instant::now())
            .map_err(error)?;
    }
    crate::report(format_args!(
        r#"{{"case":"wrong-channel","reads":0,"reaped":true}}"#
    ))?;
    Ok(())
}

pub(super) fn cpu() -> i64 {
    let ts = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
    ts.tv_sec * 1_000_000 + ts.tv_nsec / 1000
}

pub(super) fn idle(session: &mut Session, child: &ProcessSupervisor) -> io::Result<()> {
    let start = Instant::now();
    let before = cpu();
    let end = start + Duration::from_millis(500);
    let saved = session.end;
    session.end = end;
    let mut wakes = 0;
    while Instant::now() < end {
        session.wait(Some(child))?;
        if Instant::now() >= end {
            break;
        }
        wakes += 1;
        require(wakes < 1000, "busy idle loop")?;
        session.turn()?;
    }
    session.end = saved;
    crate::report(format_args!(
        r#"{{"case":"pending","elapsed_us":{},"process_cpu_us":{},"early_wakes":{wakes}}}"#,
        start.elapsed().as_micros(),
        cpu() - before
    ))?;
    Ok(())
}
pub(super) fn run() -> io::Result<()> {
    let before = DarwinProcess::open_descriptors()?;
    for case in ["controls", "exit", "loss", "grant", "idle", "wrong-channel"] {
        launch(case).map_err(|e| io::Error::other(format!("{case}: {e}")))?;
        require(
            before == DarwinProcess::open_descriptors()?,
            "descriptor leak",
        )?;
    }
    Ok(())
}

pub(super) fn repeat(mode: &str, count: usize) -> io::Result<()> {
    require((1..=1000).contains(&count), "iterations out of range")?;
    let before = DarwinProcess::open_descriptors()?;
    for _ in 0..count {
        launch(mode)?;
    }
    require(
        before == DarwinProcess::open_descriptors()?,
        "descriptor leak",
    )
}
