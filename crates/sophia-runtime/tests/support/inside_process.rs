//! A launch that fails must not leave its program behind either.
#![cfg(test)]
use super::*;

/// A real supervised namespace monitor, stopped by the caller at any moment.
fn launcher() -> Child {
    use crate::supervisor::protection::namespace_command;
    use crate::{ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec};
    let launch = ProcessLaunchSpec::new("/usr/bin/sleep").arg("30");
    let domain =
        ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell]).unwrap();
    namespace_command(&launch, &domain, |_| {})
        .unwrap()
        .spawn()
        .unwrap()
}

fn program(launcher: &mut Child) -> InsideProcess {
    let children = format!("/proc/{0}/task/{0}/children", launcher.id());
    loop {
        let started = std::fs::read_to_string(&children).unwrap();
        if let Some(pid) = parse_single_child_pid(&started) {
            return InsideProcess::hold(launcher, pid).unwrap().unwrap();
        }
    }
}

fn ended(inside: &InsideProcess) -> bool {
    let mut exit = [rustix::event::PollFd::new(
        &inside.0,
        rustix::event::PollFlags::IN,
    )];
    rustix::event::poll(&mut exit, Some(&rustix::event::Timespec::default())).unwrap() == 1
}

fn refused() -> ProtectionDomainLaunchError {
    ProtectionDomainLaunchError::Spawn("no descriptor".into())
}

#[test]
fn an_abandoned_launch_ends_the_program_it_has_just_started() {
    for refusals in [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 3, 3] {
        let mut launcher = launcher();
        let inside = program(&mut launcher);
        let mut left = refusals;
        abandon(&mut launcher, |launcher, pid| {
            if left > 0 {
                left -= 1;
                return Err(refused());
            }
            InsideProcess::hold(launcher, pid)
        });
        assert!(launcher.try_wait().unwrap().is_some());
        let gone = ended(&inside);
        inside.end().unwrap();
        assert!(gone, "after {refusals} refusals");
    }
}

#[test]
fn an_abandoned_launch_without_any_handle_outlasts_the_start_of_its_program() {
    let mut launcher = launcher();
    let inside = program(&mut launcher);
    let begun = Instant::now();
    abandon(&mut launcher, |_, _| Err(refused()));
    assert!(begun.elapsed() < ABANDON_LIMIT * 2);
    // The kernel ends it with the launcher, not before it returns.
    let until = Instant::now() + ABANDON_LIMIT;
    while !ended(&inside) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    let gone = ended(&inside);
    inside.end().unwrap();
    assert!(gone);
}

#[test]
fn a_dropped_child_leaves_no_program_behind() {
    for micros in [0, 200, 400, 600, 800, 1_000, 1_500, 3_000, 40_000] {
        for _ in 0..6 {
            let child = ProtectedChild::hold(launcher()).unwrap();
            let inside = child.inside.as_ref().unwrap().0.try_clone().unwrap();
            let inside = InsideProcess(inside);
            std::thread::sleep(Duration::from_micros(micros));
            drop(child);
            let gone = ended(&inside);
            inside.end().unwrap();
            assert!(gone, "after {micros} us");
        }
    }
}

/// Stopped while it had started nothing, a launcher starts nothing later.
#[test]
fn an_abandoned_launch_that_had_started_nothing_starts_nothing() {
    for micros in (0..2_000).step_by(100) {
        let mut launcher = launcher();
        std::thread::sleep(Duration::from_micros(micros));
        let mut held = None;
        abandon(&mut launcher, |launcher, pid| {
            let inside = InsideProcess::hold(launcher, pid)?;
            held = InsideProcess::hold(launcher, pid)?;
            Ok(inside)
        });
        assert!(launcher.try_wait().unwrap().is_some());
        if let Some(inside) = held {
            let gone = ended(&inside);
            inside.end().unwrap();
            assert!(gone, "after {micros} us");
        }
    }
}
