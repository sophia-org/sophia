//! Protected SDK programs in the diskless guest. Session owns the exec
//! gate, process supervisor, source receipt and termination. The test
//! still supplies login policy and a renderer.
use super::*;
use sophia_linux_peer::launch_limit::{LaunchLimit, Limits};
use sophia_runtime::private_transfer::{PullExit, Writer};
use std::os::unix::process::ExitStatusExt;
use std::sync::atomic::AtomicUsize;

static NEXT: AtomicUsize = AtomicUsize::new(1);
const ROLE: ProtectionDomainRole = ProtectionDomainRole::MetadataShell;

pub(super) struct Protected {
    supervisor: ProcessSupervisor,
    custody: LaunchCustody,
    relay: UnixStream,
    limit: LaunchLimit,
    leaf: String,
    exit: PullExit,
    writer: Writer,
}

fn pause(end: Instant) {
    assert!(Instant::now() < end, "protected peer timeout");
    std::thread::sleep(Duration::from_millis(1));
}

pub(super) fn launch(
    session: &mut Session,
    program: std::ffi::OsString,
    retained: bool,
) -> (
    ComponentConnectionKey,
    PathBuf,
    Protected,
    UnixStream,
    UnixStream,
) {
    let attempt = NEXT.fetch_add(1, Ordering::Relaxed);
    let leaf = format!("s{attempt}");
    let (root, parent) = match std::env::var("SOPHIA_PULL_PARENT").as_deref() {
        Ok("c") => (
            "/cg/c",
            Limits {
                memory: 256 << 20,
                tasks: 32,
            },
        ),
        Ok("rs") => (
            "/cg/rs",
            Limits {
                memory: 256 << 20,
                tasks: 32,
            },
        ),
        _ => (
            "/cg/lab",
            Limits {
                memory: 512 << 20,
                tasks: 64,
            },
        ),
    };
    let limits = Limits {
        memory: 32 << 20,
        tasks: 6,
    };
    let mut limit = LaunchLimit::reserve(Path::new(root), &leaf, parent, limits).unwrap();
    assert!(LaunchLimit::reserve(Path::new(root), &leaf, parent, limits).is_err());
    let (key, exit) = prepare_pull(session, retained);
    let lane = session.owner.connections[1]
        .trial
        .as_mut()
        .unwrap()
        .pull
        .as_mut()
        .unwrap();
    #[cfg(feature = "native-pixel-pull")]
    let lane = {
        use crate::launch_authentication::startup::preparation::NativePull;
        match lane {
            NativePull::Single(panel) => panel,
            #[cfg(feature = "experimental-output-bindings")]
            NativePull::Outputs(_) => panic!("expected one test panel"),
        }
    };
    let (relay, channel, fd, writer) = lane.reserve_launch(attempt as u64).unwrap();
    assert!(lane.reserve_launch(attempt as u64).is_err());
    let (tx, stdin) = UnixStream::pair().unwrap();
    let (stdout, rx) = UnixStream::pair().unwrap();
    rx.set_read_timeout(Some(WAIT)).unwrap();
    tx.set_write_timeout(Some(WAIT)).unwrap();
    let domain = ProtectionDomainSpec::linux_namespace([ROLE])
        .unwrap()
        .inherited_fds([0, 1])
        .unwrap()
        .path(ProtectionPath::read_only(session.directory.join("panel")))
        .unwrap();
    let mut spec = ProcessLaunchSpec::new(program)
        .arg("--pull")
        .arg(fd.to_string())
        .arg("--protected")
        .protection_domain(domain);
    if retained {
        spec = spec.arg("--frames");
    }
    let (mut gate, child) = ExecGate::new(None).unwrap();
    let mut supervisor = ProcessSupervisor::new(SupervisedProcessKind::Shell, spec)
        .with_exec_gate(child)
        .with_pipes([stdin.into(), stdout.into()]);
    // Keep the spawning thread alive for the monitor's parent-death policy.
    let placement = std::thread::spawn(move || {
        let end = Instant::now() + WAIT;
        let wrapper = loop {
            if let Some(pid) = gate.poll().unwrap() {
                break pid;
            }
            pause(end);
        };
        limit.place(wrapper).unwrap();
        gate.release().unwrap();
        (limit, wrapper)
    });
    let started = supervisor.start_with_launch_channel(channel);
    let (limit, wrapper) = placement.join().unwrap();
    assert_eq!(started.unwrap(), SupervisorEvent::ProcessStarted);
    assert_eq!(supervisor.child_id(), Some(wrapper));
    let pid = supervisor.peer_id().unwrap();
    assert_ne!(pid, wrapper);
    limit.check_member(pid).unwrap();
    let (_, unrelated) = LaunchChannel::reserve(attempt as u64).unwrap();
    assert!(
        supervisor
            .launch_custody(&unrelated.reservation(), ROLE)
            .unwrap()
            .is_none()
    );
    let custody = lane.bind_supervisor(&mut supervisor).unwrap();
    assert!(lane.bind_supervisor(&mut supervisor).is_err());
    let evidence = supervisor.protection_evidence().unwrap().clone();
    assert_eq!(evidence.peer_pid, pid);
    let (_, path) = session.begin_assigned(key, &evidence, true, 1);
    (
        key,
        path,
        Protected {
            supervisor,
            custody,
            relay,
            limit,
            leaf,
            exit,
            writer,
        },
        tx,
        rx,
    )
}

impl Protected {
    pub(super) fn kill(&self) {
        assert!(self.custody.is_live().unwrap());
        rustix::process::pidfd_send_signal(
            self.custody.try_clone_peer().unwrap(),
            rustix::process::Signal::KILL,
        )
        .unwrap();
    }

    pub(super) fn finish(self, killed: bool) {
        self.finish_held(killed).retired();
    }

    pub(super) fn finish_held(mut self, killed: bool) -> Writer {
        let end = Instant::now() + WAIT;
        loop {
            if let Some(event) = self.supervisor.poll().unwrap() {
                assert_eq!(event, SupervisorEvent::ProcessExited);
                break;
            }
            pause(end);
        }
        let status = self.supervisor.take_exit_status().unwrap();
        if killed {
            assert!(
                status.signal() == Some(9) || status.code() == Some(137),
                "{status:?}"
            );
        } else {
            assert!(status.success(), "{status:?}");
        }
        assert!(!self.custody.is_live().unwrap());
        self.relay.set_nonblocking(true).unwrap();
        assert_eq!(self.relay.read(&mut [0]).unwrap(), 0);
        loop {
            match self.limit.retire() {
                Ok(()) => break,
                Err(e) if e.kind() == ErrorKind::WouldBlock => pause(end),
                Err(e) => panic!("retire: {e}"),
            }
        }
        while !self.exit.reaped() {
            pause(end);
        }
        println!(
            "pull protected leaf={} waited=1 empty=1 custody=withdrawn",
            self.leaf
        );
        self.writer
    }
}
