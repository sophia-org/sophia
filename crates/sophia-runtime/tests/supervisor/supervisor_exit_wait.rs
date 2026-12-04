//! Exit readiness handed from an owner wait to one steady reap visit.
use super::*;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Pid, PidfdFlags, Signal, kill_process, pidfd_open};

const KIND: SupervisedProcessKind = SupervisedProcessKind::OutputAuthority;
const EXITED: Option<SupervisorEvent> = Some(SupervisorEvent::ProcessExited);

fn start(supervisor: &mut ProcessSupervisor) {
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: KIND,
            delay: Duration::ZERO,
        })
        .unwrap();
}

fn unarmed() -> ProcessSupervisor {
    let mut supervisor =
        ProcessSupervisor::new(KIND, ProcessLaunchSpec::new("/usr/bin/sleep").arg("30"));
    start(&mut supervisor);
    supervisor
}

/// A live child whose owner has made its first steady visit.
fn armed() -> ProcessSupervisor {
    let mut supervisor = unarmed();
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    supervisor
}

/// One completed zero-time poll of the offered descriptor, as an owner wait
/// makes it. False when the supervisor offered nothing.
fn wait_once(supervisor: &ProcessSupervisor) -> bool {
    let Some(wait) = supervisor.exit_wait() else {
        return false;
    };
    let mut fds = [wait.fd.clone()];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    supervisor.observe_exit_wait(&wait, &fds[0]);
    true
}

/// Kill the child and block on an independent descriptor until it is an
/// unreaped zombie.
fn kill_unreaped(supervisor: &ProcessSupervisor) {
    let pid = Pid::from_raw(supervisor.child_id().unwrap() as i32).unwrap();
    let fd = pidfd_open(pid, PidfdFlags::empty()).unwrap();
    kill_process(pid, Signal::KILL).unwrap();
    let mut fds = [PollFd::new(&fd, PollFlags::IN)];
    let five_seconds = Timespec {
        tv_sec: 5,
        tv_nsec: 0,
    };
    assert_eq!(poll(&mut fds, Some(&five_seconds)).unwrap(), 1);
}

#[test]
fn the_supervisor_stays_shareable_across_threads() {
    fn sync<T: Sync + Send>() {}
    sync::<ProcessSupervisor>();
}

#[test]
fn a_supervisor_never_given_a_steady_visit_offers_no_descriptor() {
    let mut supervisor = unarmed();
    assert!(supervisor.exit_wait().is_none());
    assert_eq!(supervisor.poll().unwrap(), None);
    assert!(supervisor.exit_wait().is_none());
}

#[test]
fn a_quiet_wait_excuses_one_steady_visit_and_a_later_exit_is_reaped_by_the_next() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    kill_unreaped(&supervisor);
    // The exit fell after the quiet poll: this visit misses it, once.
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
    assert_eq!(supervisor.child_id(), None);
}

#[test]
fn an_exit_after_a_quiet_wait_ends_the_next_wait_and_is_then_reaped() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    // The next wait finds the descriptor readable, so it cannot sleep, and
    // the visit that follows reaps.
    assert!(wait_once(&supervisor));
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
}

#[test]
fn the_ordinary_visit_reaps_whatever_the_wait_saw() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll().unwrap(), EXITED);

    // A live child: the ordinary visit spends the quiet result, so the
    // steady visit after it reaps instead of trusting an old poll.
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    assert_eq!(supervisor.poll().unwrap(), None);
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
}

#[test]
fn a_signalled_descriptor_is_not_offered_again_while_the_zombie_waits() {
    let mut supervisor = armed();
    kill_unreaped(&supervisor);
    assert!(wait_once(&supervisor));
    // No visit yet, as in a phase that does not poll the supervisor.
    for _ in 0..3 {
        assert!(supervisor.exit_wait().is_none());
    }
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
}

#[test]
fn only_the_latest_registration_and_its_own_descriptor_can_report() {
    let mut supervisor = armed();
    // Registered, and the wait failed before any result existed.
    assert!(supervisor.exit_wait().is_some());
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);

    // A quiet result for an older registration arrives after a newer one.
    let mut supervisor = armed();
    let older = supervisor.exit_wait().unwrap();
    let mut fds = [older.fd.clone()];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    let newer = supervisor.exit_wait().unwrap();
    supervisor.observe_exit_wait(&older, &fds[0]);
    // Another child's quiet descriptor presented under the newer one.
    let other = armed();
    let foreign = other.exit_wait().unwrap();
    let mut fds = [foreign.fd.clone()];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    supervisor.observe_exit_wait(&newer, &fds[0]);
    // Another child's registration carrying the same count, presented with
    // this child's own quiet descriptor.
    let mut fds = [newer.fd.clone()];
    poll(&mut fds, Some(&Timespec::default())).unwrap();
    let _ = other.exit_wait().unwrap();
    let same_count = other.exit_wait().unwrap();
    supervisor.observe_exit_wait(&same_count, &fds[0]);
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
}

#[test]
fn a_new_registration_discards_an_unused_quiet_result() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    assert!(supervisor.exit_wait().is_some());
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);
}

#[test]
fn termination_ignores_a_quiet_result_and_offers_nothing() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    supervisor.request_termination().unwrap();
    assert!(!wait_once(&supervisor));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    // Every visit is the termination visit; none is excused.
    while supervisor.poll_after_owner_wait().unwrap() != EXITED {
        assert!(std::time::Instant::now() < deadline, "child did not exit");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(supervisor.child_id(), None);
    assert!(!wait_once(&supervisor));
}

#[test]
fn a_replacement_child_inherits_neither_a_quiet_result_nor_the_signalled_latch() {
    let mut supervisor = armed();
    assert!(wait_once(&supervisor));
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    assert!(wait_once(&supervisor));
    assert!(supervisor.exit_wait().is_none());
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);

    start(&mut supervisor);
    // The new child has no descriptor until its own first steady visit, and
    // nothing observed for the old one excuses that visit.
    assert!(supervisor.exit_wait().is_none());
    kill_unreaped(&supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), EXITED);

    start(&mut supervisor);
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    assert!(wait_once(&supervisor));
}

#[test]
fn a_live_child_is_quiet_wait_after_wait_and_unobserved_visits_still_reap() {
    let mut supervisor = armed();
    for _ in 0..3 {
        assert!(wait_once(&supervisor));
        assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
        assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
        assert!(supervisor.child_id().is_some());
    }
}
