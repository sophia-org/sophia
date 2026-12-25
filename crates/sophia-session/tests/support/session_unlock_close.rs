//! t380: closing an idle unlock agent is not an agent failure.
use crate::session_lock_input::SessionUnlockAuthenticator;
use crate::session_unlock_supervisor::{
    SupervisedAuthenticator, UnlockAgent, UnlockAgentLauncher, UnlockSupervision,
};
use sophia_factotum::launch::queue;
use std::{
    os::fd::BorrowedFd,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

const CASE: &str = "SOPHIA_UNLOCK_CLOSE_CASE";
const READY: &str = "sophia_live_session_lock schema=1 status=authenticator_ready";
const FAILED: &str = "sophia_live_session_lock schema=1 status=authenticator_failed error=Closed";
const LIMIT: Duration = Duration::from_secs(5);

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Reports `Closed` when its queue closes, as the Factotum agent does.
struct Agent {
    ingress: queue::Ingress,
    _owner: queue::Owner,
    waiting: mpsc::Sender<()>,
}

impl UnlockAgent for Agent {
    fn launch_ingress(&self) -> Option<queue::Ingress> {
        Some(self.ingress.clone())
    }
    fn wait_for_work(&self, wake: BorrowedFd<'_>, deadline: Instant) -> std::io::Result<bool> {
        use rustix::event::{PollFd, PollFlags};
        self.waiting.send(()).unwrap();
        let mut fds = [PollFd::from_borrowed_fd(wake, PollFlags::IN)];
        sophia_wake::wait(&mut fds, Some(deadline)).map(|_| true)
    }
    fn begin_login(&mut self, _: &[u8]) -> Result<(), String> {
        unreachable!("these agents stay idle")
    }
    fn poll_login(&mut self) -> Result<Option<bool>, String> {
        self.ingress
            .is_open()
            .then_some(None)
            .ok_or("Closed".into())
    }
    fn gone(&mut self) -> bool {
        false
    }
}

struct Launcher(mpsc::Sender<()>);

impl UnlockAgentLauncher for Launcher {
    type Agent = Agent;
    fn launch(&mut self) -> Result<Agent, String> {
        let (ingress, owner) = queue::channel();
        Ok(Agent {
            ingress,
            _owner: owner,
            waiting: self.0.clone(),
        })
    }
}

/// Session output installs once per process, so each case runs in a child.
fn run_child(case: &str) {
    let module = module_path!().split_once("::").unwrap().1;
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--ignored", "--nocapture"])
        .arg(format!("{module}::child"))
        .env(CASE, case)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && text.contains("1 passed"),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn closing_an_idle_authenticator_reports_no_failure() {
    run_child("close");
}

#[test]
fn a_queue_closed_while_session_runs_is_reported_and_replaced() {
    run_child("invalidate");
}

#[test]
#[ignore = "child entry, invoked only by the parent tests"]
fn child() {
    let Ok(case) = std::env::var(CASE) else {
        return;
    };
    let record = |line: &str| LINES.lock().unwrap().push(line.to_owned());
    crate::output::install(crate::output::SessionOutput::new(record, record)).unwrap();
    let (waiting, waits) = mpsc::channel();
    let authenticator = SupervisedAuthenticator::start(
        Launcher(waiting),
        UnlockSupervision {
            first_restart: Duration::from_millis(10),
            longest_restart: Duration::from_millis(10),
            liveness: Duration::from_secs(30),
        },
        || {},
    )
    .unwrap();
    waits.recv_timeout(LIMIT).expect("the first agent idles");
    if case == "invalidate" {
        let connection = authenticator.launch_service().current().unwrap();
        connection.ingress.invalidate();
        waits.recv_timeout(LIMIT).expect("a replacement idles");
        assert!(authenticator.available());
        assert_eq!(*LINES.lock().unwrap(), [READY, FAILED, READY]);
        return;
    }
    drop(authenticator);
    // The supervisor thread owns the last sender, so its end closes the channel.
    assert_eq!(
        waits.recv_timeout(LIMIT),
        Err(mpsc::RecvTimeoutError::Disconnected),
        "the supervisor stops without another agent"
    );
    assert_eq!(*LINES.lock().unwrap(), [READY]);
}
