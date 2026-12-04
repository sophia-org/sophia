use super::*;
use rustix::event::{PollFlags, Timespec, poll};
use sophia_runtime::{ProcessLaunchSpec, SupervisedProcessKind, SupervisorCommand, SupervisorEvent};
use std::time::Duration;

const KIND: SupervisedProcessKind = SupervisedProcessKind::OutputAuthority;

fn sleeper() -> ProcessSupervisor {
    let mut supervisor = ProcessSupervisor::new(KIND, ProcessLaunchSpec::new("/usr/bin/sleep").arg("30"));
    supervisor
        .apply(SupervisorCommand::StartProcess {
            process: KIND,
            delay: Duration::ZERO,
        })
        .unwrap();
    // The first steady visit opens the exit descriptor.
    assert_eq!(supervisor.poll_after_owner_wait().unwrap(), None);
    supervisor
}

fn kill_and_await(supervisor: &ProcessSupervisor) {
    let pid = rustix::process::Pid::from_raw(supervisor.child_id().unwrap() as i32).unwrap();
    let fd = rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
    let mut fds = [PollFd::new(&fd, PollFlags::IN)];
    let wait = Timespec {
        tv_sec: 5,
        tv_nsec: 0,
    };
    assert_eq!(poll(&mut fds, Some(&wait)).unwrap(), 1);
}

#[test]
fn each_supervisor_gets_its_own_result_after_earlier_descriptors_and_a_skipped_one() {
    let mut quiet = sleeper();
    let mut terminating = sleeper();
    terminating.request_termination().unwrap();
    let mut exited = sleeper();
    kill_and_await(&exited);
    let (earlier, _peer) = std::os::unix::net::UnixStream::pair().unwrap();

    {
        let mut fds = smallvec::SmallVec::new();
        fds.push(PollFd::new(&earlier, PollFlags::IN));
        let waits = subscribe([&quiet, &terminating, &exited].into_iter(), &mut fds);
        // The terminating child registered nothing and shifts no one's result.
        assert_eq!(fds.len(), 3);
        assert_eq!(poll(&mut fds, Some(&Timespec::default())).unwrap(), 1);
        waits.observe(&fds);

        // The exited child is not offered again before it is reaped.
        let mut again = smallvec::SmallVec::new();
        let _ = subscribe([&exited].into_iter(), &mut again);
        assert!(again.is_empty());
    }

    kill_and_await(&quiet);
    let reaped = Some(SupervisorEvent::ProcessExited);
    assert_eq!(quiet.poll_after_owner_wait().unwrap(), None);
    assert_eq!(quiet.poll_after_owner_wait().unwrap(), reaped);
    assert_eq!(exited.poll_after_owner_wait().unwrap(), reaped);
    terminating.terminate().unwrap();
}

#[test]
fn a_wait_that_never_reports_leaves_every_visit_on_the_ordinary_reap() {
    let mut supervisor = sleeper();
    {
        let mut fds = smallvec::SmallVec::new();
        let _waits = subscribe([&supervisor].into_iter(), &mut fds);
        assert_eq!(fds.len(), 1);
    }
    kill_and_await(&supervisor);
    assert_eq!(
        supervisor.poll_after_owner_wait().unwrap(),
        Some(SupervisorEvent::ProcessExited)
    );
}
