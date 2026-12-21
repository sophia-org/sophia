//! Manual conformance host for a bounded disposable Session. Only a test
//! launcher can supply the signer and relay observations. No public endpoint.
use super::operator_admission::{Signer, TrialDisplay};
use super::*;
use crate::operator::*;
use crate::session_lock::SessionLockState;
use sophia_9p_client::client::{Client, ClientLimits};
use sophia_factotum::operator::Purpose;
use sophia_protocol::{ControlCatalog, ControlOutcome, ControlOwner, inspection::*};
use sophia_runtime::{AdminClient, OperatorProfile};
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

enum Event {
    Challenge(Box<Challenge>),
    Review(Box<Statement>),
    Display(Box<Indicator>),
    Granted(OperatorStreams),
    Stopped,
}

enum Reply {
    Proof(u64, Vec<u8>),
    Approved(Box<Statement>),
    Visible(Box<Indicator>),
    Stop,
}

#[derive(PartialEq)]
enum Phase {
    Waiting,
    Proving,
    Active,
    Stopped,
}

struct Trial {
    screen: TrialDisplay,
    console: UnixStream,
    indicator: Option<Box<Indicator>>,
    signer: Signer,
    scope: Vec<String>,
    events: SyncSender<Event>,
    replies: Receiver<Reply>,
    wake: Option<sophia_wake::Notifier>,
    phase: Phase,
}

impl OperatorHost for Trial {
    fn validate(
        &self,
        config: &PersistentXtermSessionConfig,
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert!(
            !config.native_scanout
                && config.input_devices.is_empty()
                && config.input_seat.is_none()
        );
        assert!(
            config
                .max_runtime
                .is_some_and(|d| d <= Duration::from_secs(60))
        );
        assert!(!config.admit_xtest && config.factotum.is_some());
        assert_ne!(
            config.control_access,
            sophia_config::DesktopControlAccess::HostAdmin
        );
        assert_ne!(
            config.inspection_access,
            sophia_config::DesktopInspectionAccess::HostAdmin
        );
        Ok(())
    }

    fn connect(
        &mut self,
        launches: &crate::launch_authentication::LaunchCoordinator,
        wake: sophia_wake::Notifier,
    ) -> Result<AuthenticatedSeat, Box<dyn std::error::Error>> {
        self.wake = Some(wake);
        Ok(AuthenticatedSeat::new(Desktop::Disposable, launches)?)
    }

    fn service(
        &mut self,
        seat: &mut AuthenticatedSeat,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
        public: &LivePublicPolicyState,
    ) {
        if self.phase == Phase::Active {
            if !console_connected(&self.console) {
                seat.indicator_lost(self.indicator.as_ref().unwrap());
                self.phase = Phase::Stopped;
                return;
            }
            match self.replies.try_recv() {
                Ok(Reply::Stop) => {
                    assert!(seat.stop_current());
                    self.screen.clear();
                    eprintln!("operator_trial status=stopped");
                    self.phase = Phase::Stopped;
                    self.events.try_send(Event::Stopped).unwrap();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => (),
                _ => {
                    seat.interrupt();
                    self.phase = Phase::Stopped;
                }
            }
            return;
        }
        if self.phase == Phase::Stopped {
            return;
        }
        if !public.configured || public.reducer.scene().surfaces.len() < 2 {
            return;
        }
        let Some(source) = public
            .inspection
            .as_ref()
            .and_then(|i| i.service.operator_source())
        else {
            return;
        };
        if self.phase == Phase::Waiting {
            let mut permitted = catalog.clone();
            permitted
                .commands
                .retain(|c| c.owner == ControlOwner::Policy && self.scope.contains(&c.name));
            assert_eq!(
                permitted.commands.len(),
                self.scope.len(),
                "unavailable or ineligible action in requested scope"
            );
            let mut policy = self.signer.policy(permitted);
            policy.profile = OperatorProfile::Isolated;
            policy.consent = AssistantConsent::AskEveryTime;
            policy.inspection = std::num::NonZeroU64::new(source.generation());
            seat.begin(Request::Enroll(policy), self.signer.peer(), lock, catalog)
                .unwrap();
            self.phase = Phase::Proving;
            return;
        }
        if let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Proof(attempt, proof) => seat.submit_proof(attempt, &proof).unwrap(),
                Reply::Approved(s) if s.purpose == Purpose::Enroll => {
                    assert!(
                        seat.settle_visible(
                            self.screen.receipt(),
                            &s,
                            Decision::ConfirmEnrollment,
                            lock,
                            catalog
                        )
                        .unwrap()
                        .is_none()
                    );
                    seat.begin(self.signer.request(), self.signer.peer(), lock, catalog)
                        .unwrap();
                }
                Reply::Approved(s) => {
                    let display = seat
                        .settle_visible(
                            self.screen.receipt(),
                            &s,
                            Decision::ApproveOnce,
                            lock,
                            catalog,
                        )
                        .unwrap()
                        .unwrap();
                    self.screen.show(seat);
                    self.events
                        .try_send(Event::Display(Box::new(display)))
                        .unwrap();
                }
                Reply::Visible(display) => {
                    if !console_connected(&self.console) {
                        seat.indicator_lost(&display);
                        self.phase = Phase::Stopped;
                        return;
                    }
                    let streams = seat
                        .presented_visible(
                            self.screen.receipt(),
                            &display,
                            Some(source),
                            lock,
                            catalog,
                        )
                        .unwrap();
                    display.watch(self.console.try_clone().unwrap()).unwrap();
                    self.indicator = Some(display);
                    seat.set_owner_wake(self.wake.as_ref().unwrap().clone());
                    eprintln!("operator_trial status=active profile=isolated consent=once");
                    self.events.try_send(Event::Granted(streams)).unwrap();
                    self.phase = Phase::Active;
                    return;
                }
                Reply::Stop => panic!("agent started before approval"),
            }
        }
        match seat.poll(lock, catalog).unwrap() {
            None => (),
            Some(Progress::Challenge(ch)) => self
                .events
                .try_send(Event::Challenge(Box::new(ch)))
                .unwrap(),
            Some(Progress::Verified(s)) => {
                self.screen.show(seat);
                self.events.try_send(Event::Review(Box::new(s))).unwrap()
            }
        }
    }
}

#[test]
#[ignore = "needs a supplied, isolated, device-hidden Session and two independent application windows"]
fn delegated_desktop() {
    let _ = crate::install_session_output(crate::SessionOutput::new(
        |line| eprintln!("{line}"),
        |line| eprintln!("{line}"),
    ));
    let args = [
        "--no-input",
        "--session-mode=normal",
        "--session-start=terminal",
        "--session-app=terminal=/probe/focus",
        "--session-action-app=terminal=terminal",
        "--session-app=browser=/usr/bin/true",
        "--session-action-app=browser=browser",
        "--max-runtime-ms=6000",
        "--wm-interface=sophia_wm_v1",
        "--wm-transport=9p2000.L",
        "--wm-process=/build/wm",
        "--config=/probe/core.kdl",
        "--desktop-profile=/probe/desktop.kdl",
        "--display=:95",
        "--factotum-agent=/build/sophia-factotum",
        "--factotum-pam-helper=/helper/pam",
    ]
    .map(String::from);
    let actions: Vec<String> =
        serde_json::from_str(&std::env::var("SOPHIA_TRIAL_ACTIONS").unwrap()).unwrap();
    assert!(!actions.is_empty() && actions.len() <= 8);
    let mut scope = actions.clone();
    scope.sort();
    scope.dedup();
    let (events, rx) = sync_channel(1);
    let (tx, replies) = sync_channel(1);
    // Private test launcher only. Never inherit its channel into an application.
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let console = UnixStream::from(stdin.as_fd().try_clone_to_owned().unwrap());
    let trial = Trial {
        screen: TrialDisplay::new(),
        console: console.try_clone().unwrap(),
        indicator: None,
        events,
        replies,
        signer: Signer::new(42),
        scope: scope.clone(),
        wake: None,
        phase: Phase::Waiting,
    };
    let worker = std::thread::spawn(move || operate(rx, tx, scope, actions, console));
    let mut stage = crate::diagnostics::SessionRunStage::Startup;
    run_session(&args, &mut stage, Some(Box::new(trial)), |bubblewrap| {
        // The test executable cannot re-exec as a broker.
        LiveMetadataBroker::start_executable(std::path::Path::new("/build/sophia"), bubblewrap)
    })
    .unwrap();
    worker.join().unwrap();
}

// An unexpected message, EOF or failure ends this one-use display.
fn console_connected(console: &UnixStream) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::new(console, PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(0))
}

// Test barrier to the launcher outside the disposable desktop. Keep all
// formatting and waits on the worker, never inside the Session owner loop.
fn show(console: &mut UnixStream, stage: &str, s: &Statement) {
    let mut receipt = [0u8; 16];
    assert_eq!(
        rustix::rand::getrandom(&mut receipt, rustix::rand::GetRandomFlags::NONBLOCK).unwrap(),
        receipt.len()
    );
    let frame = serde_json::json!({
        "stage": stage,
        "receipt": receipt,
        "key": sophia_factotum::operator::fingerprint(s.policy.key),
        "expires": s.policy.expires_unix,
        "lease": s.lease_ms,
        "catalog": s.policy.commands.generation,
        "inspection": s.policy.inspection,
        "commands": s.policy.commands.commands.iter().map(|c| &c.name).collect::<Vec<_>>(),
    });
    writeln!(console, "{frame}").unwrap();
    let mut answer = [0u8; 16];
    console.read_exact(&mut answer).unwrap();
    assert!(answer == receipt, "launcher did not acknowledge this frame");
}

fn operate(
    rx: Receiver<Event>,
    replies: SyncSender<Reply>,
    scope: Vec<String>,
    actions: Vec<String>,
    mut console: UnixStream,
) {
    let timeout = Some(Duration::from_secs(2));
    console.set_read_timeout(timeout).unwrap();
    console.set_write_timeout(timeout).unwrap();
    let signer = Signer::new(42);
    let next = || rx.recv_timeout(Duration::from_secs(8)).unwrap();
    for purpose in [Purpose::Enroll, Purpose::Admit] {
        let Event::Challenge(ch) = next() else {
            panic!()
        };
        let s = &ch.statement;
        assert_eq!(s.purpose, purpose);
        assert_eq!(s.desktop, Desktop::Disposable);
        assert_eq!(s.policy.profile, OperatorProfile::Isolated);
        assert_eq!(s.policy.consent, AssistantConsent::AskEveryTime);
        assert_eq!(s.policy.principal, signer.principal());
        assert!(s.policy.inspection.is_some());
        assert!(
            s.policy
                .commands
                .commands
                .iter()
                .all(|c| c.owner == ControlOwner::Policy)
        );
        assert!(
            s.policy
                .commands
                .commands
                .iter()
                .map(|c| &c.name)
                .eq(&scope)
        );
        replies
            .send(Reply::Proof(s.attempt, signer.sign(&ch)))
            .unwrap();
        let Event::Review(verified) = next() else {
            panic!()
        };
        assert!(*verified == *s);
        show(
            &mut console,
            if purpose == Purpose::Enroll {
                "enroll"
            } else {
                "admit"
            },
            s,
        );
        replies.send(Reply::Approved(verified)).unwrap();
    }
    let Event::Display(indicator) = next() else {
        panic!()
    };
    show(&mut console, "active", indicator.statement());
    replies.send(Reply::Visible(indicator)).unwrap();
    let Event::Granted(streams) = next() else {
        panic!()
    };
    console.write_all(b"active\n").unwrap();
    // Only these two 9P streams and a private test barrier enter the agent.
    let mut command = std::process::Command::new("/usr/bin/bwrap");
    let (mut barrier, child_end) = UnixStream::pair().unwrap();
    let commands = streams.commands.unwrap();
    let view = streams.inspection.unwrap();
    if std::path::Path::new("/build/command-peer").is_file() {
        assert_eq!(actions.len(), 1);
        command.args(["--ro-bind", "/build/command-peer", "/command-peer"]);
    }
    command
        .args([
            "--die-with-parent",
            "--unshare-user",
            "--unshare-all",
            "--disable-userns",
            "--cap-drop",
            "ALL",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--symlink",
            "usr/lib",
            "/lib",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--chdir",
            "/tmp",
            "--ro-bind",
        ])
        .arg(std::env::current_exe().unwrap())
        .args(["/agent", "--clearenv", "--setenv", "COMMAND_FD"])
        .arg(commands.as_raw_fd().to_string())
        .args(["--setenv", "VIEW_FD"])
        .arg(view.as_raw_fd().to_string())
        .args(["--setenv", "ACTIONS"])
        .arg(serde_json::to_string(&actions).unwrap())
        .args([
            "/agent",
            "--ignored",
            "--exact",
            "live_session::tests::operator_desktop::agent",
            "--nocapture",
        ])
        .stdin(std::process::Stdio::from(OwnedFd::from(child_end)));
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, commands.into(), Some(view.into()))
        .unwrap();
    let mut child = command.spawn().unwrap();
    drop(command);
    barrier
        .set_read_timeout(Some(Duration::from_secs(9)))
        .unwrap();
    let mut token = [0];
    let ready = barrier.read_exact(&mut token);
    replies.send(Reply::Stop).unwrap();
    assert!(matches!(next(), Event::Stopped));
    console.write_all(b"stopped\n").unwrap();
    if ready.is_ok() && token == [1] {
        barrier.write_all(&[2]).unwrap();
    } else {
        let _ = child.kill();
    }
    assert!(child.wait().unwrap().success() && token == [1]);
}

#[test]
#[ignore = "receives two private 9P streams from delegated_desktop"]
fn agent() {
    assert!(std::env::var_os("DISPLAY").is_none());
    assert!(!std::path::Path::new("/tmp/.X11-unix").exists());
    let actions: Vec<String> = serde_json::from_str(&std::env::var("ACTIONS").unwrap()).unwrap();
    let mut scope = actions.clone();
    scope.sort();
    scope.dedup();
    let stream = |name| {
        let fd: i32 = std::env::var(name).unwrap().parse().unwrap();
        assert!(fd >= 3);
        UnixStream::from(sophia_linux_peer::duplicate_inherited_fd(fd).unwrap())
    };
    let commands = stream("COMMAND_FD");
    let mut internal = if std::path::Path::new("/command-peer").is_file() {
        assert_eq!(actions.len(), 1);
        None
    } else {
        let mut client = AdminClient::over(commands.try_clone().unwrap()).unwrap();
        let permitted = client.commands().unwrap();
        assert!(permitted.commands.iter().map(|c| &c.name).eq(&scope));
        eprintln!("operator_trial commands={scope:?} inspection=granted");
        Some((client, permitted))
    };
    let mut view = Client::over(stream("VIEW_FD"), ClientLimits::default()).unwrap();
    let root = view.attach(b"", b"").unwrap();
    let mut observe = || {
        let mut file = view.walk(&root, &[b"snapshot"]).unwrap();
        view.open(&mut file, false).unwrap();
        let bytes = view
            .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
            .unwrap();
        view.clunk(file).unwrap();
        let snapshot = decode_inspection_snapshot(&bytes).unwrap().snapshot;
        assert_eq!(snapshot.state, InspectionState::Ready);
        assert_eq!(snapshot.surfaces.len(), 2);
        snapshot.outputs[0].focus.unwrap()
    };
    let mut focus = observe();
    for name in actions {
        if let Some((client, permitted)) = &mut internal {
            let command = permitted.commands.iter().find(|c| c.name == name).unwrap();
            let outcome = client.invoke(command.clone()).unwrap();
            eprintln!(
                "operator_trial action={name:?} outcome={:?} before={focus:?}",
                outcome.1
            );
            assert_eq!(outcome.1, ControlOutcome::Committed);
        } else {
            // Exactly one command client speaks 9P here. Its supervisor
            // retains a duplicate only to keep the combined lease open.
            let mut peer = std::process::Command::new("/command-peer");
            peer.env_clear()
                .args(["-", &name, "operator-desktop"])
                .stdin(std::process::Stdio::from(OwnedFd::from(
                    commands.try_clone().unwrap(),
                )));
            sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut peer);
            assert!(peer.status().unwrap().success());
            eprintln!("operator_trial command_peer=exited action={name:?} before={focus:?}");
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let after = observe();
            if after != focus {
                eprintln!("operator_trial observed={after:?}");
                focus = after;
                break;
            }
            assert!(Instant::now() < deadline, "focus unchanged");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let mut barrier = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned().unwrap());
    if internal.is_none() {
        assert!(
            console_connected(&commands),
            "command stream ended before stop"
        );
    }
    barrier.write_all(&[1]).unwrap();
    let mut token = [0];
    barrier.read_exact(&mut token).unwrap();
    assert_eq!(token, [2]);
    if let Some((mut client, _)) = internal {
        assert!(client.commands().is_err());
    } else {
        // No second attach and no replay after the peer exits.
        commands.set_nonblocking(false).unwrap();
        commands
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        match (&commands).read(&mut [0]) {
            Ok(0) => (),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => (),
            result => panic!("command connection after stop: {result:?}"),
        }
    }
    assert!(view.walk(&root, &[b"snapshot"]).is_err());
    eprintln!("operator_trial stop=pass");
}
