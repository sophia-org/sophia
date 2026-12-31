/// Pause after the last byte, while the authenticated connection and
/// its last Configure are still live. Revoke the actual recipe grant.
#[cfg(all(target_os = "linux", not(t461_slot)))]
#[test]
fn a_completed_transfer_cannot_outlive_its_recipe_or_configure() {
    use crate::namespace_launch::dispatch::transfer::Case;
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Case::Current, Case::Superseded, Case::Revoked] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
}

#[cfg(t461_slot)]
#[test]
#[cfg(not(t461_pull))]
#[ignore = "only guest PID 1 supplies the copy device"]
fn guest_fixed_slot_publication() {
    use crate::namespace_launch::dispatch::transfer::Case::*;
    use t461_slot::{CREATE, Key, groups};
    assert_eq!(
        std::fs::read_link("/proc/self/fd/0").unwrap(),
        std::path::Path::new("/dev/t461-copy")
    );
    groups::parent_limits();
    println!("\nslot dispatch pool=139264 attempts=6");
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Current, Superseded, Revoked, Interrupted, Silent] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
    // The interrupted case launched a second application while the first
    // was stalled. Even clean retirements cannot replenish six credits.
    assert_eq!(
        Key(0, 7).issue(CREATE, 0, 0, 0).unwrap_err().raw_os_error(),
        Some(22)
    );
    println!("slot attempts=6 excess=22");
    groups::totals();
}

#[cfg(t461_slot)]
#[cfg(t461_pull)]
#[test]
#[ignore = "only the disposable pull guest supplies the helper and groups"]
fn guest_pull_publication() {
    use crate::namespace_launch::dispatch::transfer::Case::*;
    use t461_slot::groups;
    assert!(
        std::fs::read_to_string("/proc/cmdline")
            .unwrap()
            .split_whitespace()
            .any(|v| v == "sophia.t461=disposable")
    );
    groups::parent_limits();
    groups::member("/cg/lab/owner", std::process::id());
    println!("\npull dispatch attempts=6");
    let parent = super::image_budget::ImageBudget::new(super::image_budget::ALL_APPLICATIONS_BYTES);
    for case in [Current, Superseded, Revoked, Interrupted, Silent] {
        exercise_publication(case, &parent);
        assert_eq!(parent.used(), 0);
    }
    groups::totals();
}

#[cfg(target_os = "linux")]
fn exercise_publication(
    case: crate::namespace_launch::dispatch::transfer::Case,
    parent: &super::image_budget::ImageBudget,
) {
    let mut f = Fixture::new();
    let deadline = Instant::now() + LIMIT;
    #[cfg(not(t461_slot))]
    let (_bootstrap, launch) = window_child("recipe-transfer", "recipe_transfer_child");
    #[cfg(not(t461_slot))]
    let (mut running, reference) = start(&mut f, launch, deadline);
    #[cfg(t461_slot)]
    let ((mut running, reference), group, socket) = {
        use crate::namespace_launch::dispatch::transfer::Case::*;
        let (group, argument) = match case {
            Current => ("/cg/lab/p1", "current"),
            Superseded => ("/cg/lab/p2", "superseded"),
            Revoked => ("/cg/lab/p3", "revoked"),
            Interrupted => ("/cg/lab/p4", "interrupted"),
            Neighbour => ("/cg/lab/p5", "neighbour"),
            Silent => ("/cg/lab/p6", "silent"),
        };
        let (owner, peer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let launch = ProcessLaunchSpec::new("/usr/bin/slot-child")
            .arg("/owner")
            .arg("unused")
            .arg(argument)
            .protection_domain(
                ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                    .unwrap()
                    .inherited_fds([0, 1])
                    .unwrap()
                    .path(ProtectionPath::read_only("/owner"))
                    .unwrap(),
            );
        (
            start_with(&mut f, launch, deadline, Some((group, peer.into()))),
            group,
            owner,
        )
    };
    let pid = running.peer_id().unwrap();
    #[cfg(t461_slot)]
    let (launch, receipt) = {
        let limit = running.slot.as_ref().unwrap().limit.as_ref().unwrap();
        limit.check(pid).unwrap();
        assert!(limit.check(std::process::id()).is_err());
        // The wrapper is in the same leaf, but is not the authorized peer.
        assert!(limit.check(running.process_id().unwrap()).is_err());
        t461_slot::groups::member(group, pid);
        t461_slot::groups::member(group, running.process_id().unwrap());
        crate::namespace_launch::dispatch::transfer::slot::Launch::new(case, pid, socket)
    };
    let mut host = image_host(sophia_runtime::EngineInstance::next().unwrap());
    host.account = parent.within(super::image_budget::LAUNCH_ACCOUNT_BYTES);
    let mut limits = *host.grant.channel();
    limits.hello_timeout_ms = 500;
    limits.validation_timeout_ms = 2000;
    host.grant = host.grant.for_channel(limits).unwrap();
    let next = std::sync::atomic::AtomicU32::new(1);
    host.surface =
        Arc::new(move || sophia_protocol::SurfaceId::new(next.fetch_add(1, Ordering::Relaxed), 1));
    let wrapper = sophia_linux_peer::child_exit_handle(running.process_id().unwrap()).unwrap();
    let account = host.account.clone();
    let wake = f.wake.notifier();
    #[cfg(t461_slot)]
    let previous = {
        use crate::namespace_launch::dispatch::transfer::{Case, service, slot};
        #[cfg(not(t461_pull))]
        use t461_slot::{COPYING, STATUS};
        let (windows, signals) = service::setup(host, launch, pid, deadline);
        running
            .serve_application(&reference, windows, wake)
            .unwrap();
        let mut withdrew = false;
        while !running.services[0].finished() {
            assert!(Instant::now() < deadline, "application worker");
            f.auth.tick();
            if let Ok(held) = signals.revoke.try_recv() {
                assert!(!withdrew);
                if let Some(key) = held {
                    let view = running.names.as_ref().unwrap().current().unwrap();
                    service::check_sibling(key, view.directory());
                    assert_eq!(case, Case::Interrupted);
                    assert_eq!(parent.used(), slot::TOTAL);
                    #[cfg(t461_pull)]
                    if std::env::var_os("SOPHIA_PULL_GUEST").is_some() {
                        for peer in ["/usr/bin/pull-c", "/usr/bin/pull-rs"] {
                            key.check_held();
                            crate::shell_component_connections::draw_during_window_stall(peer);
                            key.check_held();
                            assert_eq!(parent.used(), slot::TOTAL);
                            println!("pull overlap held=4 peer={peer} frames=2 refunded=1");
                        }
                    }
                    // A separate worker selects both frames for display
                    // and retires while the first copy is still held.
                    exercise_publication(Case::Neighbour, parent);
                    #[cfg(t461_pull)]
                    key.check_held();
                    #[cfg(not(t461_pull))]
                    assert_eq!(key.control(STATUS), COPYING);
                    assert_eq!(parent.used(), slot::TOTAL);
                    println!(
                        "slot overlap held=4 neighbour=5 retired=5 remaining={}",
                        slot::TOTAL
                    );
                }
                if case == Case::Neighbour {
                    assert_eq!(parent.used(), 2 * slot::TOTAL);
                    println!("slot shared epoch=5 parent={}", parent.used());
                }
                service::check_live(&wrapper);
                running.names.as_mut().unwrap().revoke_grants();
                withdrew = true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!running.services[0].failed());
        assert!(withdrew);
        signals.done.try_recv().unwrap()
    };
    #[cfg(not(t461_slot))]
    {
        let index = running
            .endpoints
            .iter()
            .position(|e| e.listener.endpoint.endpoint.service == reference)
            .unwrap();
        let endpoint = running.endpoints.remove(index);
        let (complete, ready) = std::sync::mpsc::sync_channel(1);
        let (release, revoked) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            crate::namespace_launch::dispatch::transfer::run(
                endpoint,
                pid,
                host,
                wake,
                deadline,
                case,
                || {
                    complete.send(()).unwrap();
                    revoked
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .unwrap();
                },
            );
        });
        let mut withdrew = false;
        while !worker.is_finished() {
            assert!(Instant::now() < deadline, "recipe transfer");
            f.auth.tick();
            if ready.try_recv().is_ok() {
                assert!(!withdrew);
                use rustix::event::{PollFd, PollFlags, Timespec, poll};
                let mut fds = [PollFd::new(&wrapper, PollFlags::IN)];
                assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 0);
                running.names.as_mut().unwrap().revoke_grants();
                withdrew = true;
                release.send(()).unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        worker.join().unwrap();
        assert!(withdrew);
    }
    #[cfg(not(t461_slot))]
    assert_eq!(account.used(), 0);
    #[cfg(t461_slot)]
    receipt.pending(&account);
    loop {
        assert!(Instant::now() < deadline, "application exit");
        f.auth.tick();
        let supervisor = running.supervisor.as_mut().unwrap();
        supervisor.poll().unwrap();
        if let Some(status) = supervisor.take_exit_status() {
            assert!(status.success(), "{status:?}");
            break;
        }
    }
    drop(running);
    f.reclaimed();
    #[cfg(t461_slot)]
    {
        println!("limit launch group={group} peer={pid} waited=1 empty=1");
        receipt.finish(group, &account, previous);
    }
}
