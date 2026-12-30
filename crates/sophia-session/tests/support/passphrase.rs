//! From the connector to a program in the sandbox of a real recipe, and back.
//! The program is a shell script. No window opens and no X client connects.
#![cfg(test)]
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use crate::namespace_launch::ApplicationProcessEvent;
use crate::namespace_launch::native_windows::NativeWindows;
use sophia_config::namespace_policy::NamespaceRecipeConfig;
use sophia_runtime::passphrase::ask;
use std::io::{BufRead, BufReader, PipeWriter, Write, pipe};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

const GROUP: u32 = 7;
/// Answers each line, and says a word where nobody may keep it.
const PROMPT: &str = "echo kept-nowhere >&2; echo \"OK ${HOME-none} ${CARGO_MANIFEST_DIR-none}\"; \
    while read -r line; do echo \"D $line\"; [ \"$line\" = BYE ] && exit 0; done; sleep 60";

fn application(program: &str) -> SessionApplicationSpec {
    SessionApplicationSpec {
        id: "ask".into(),
        executable: "/usr/bin/bash".into(),
        placement_classification: None,
        arguments: ["--noprofile", "--norc", "-c", program]
            .map(String::from)
            .to_vec(),
    }
}

fn policy(profile: NamespaceRecipeProfile, kept: bool) -> NamespacePolicyConfig {
    let recipe = NamespaceRecipeConfig {
        name: "prompt".into(),
        profile,
        source: None,
        request: vec![],
        publish: vec![],
        developer_launch: false,
        capture_outputs: vec![],
        services: vec![],
    };
    NamespacePolicyConfig {
        grants: Default::default(),
        agent_never: kept.then(|| "prompt".into()).into_iter().collect(),
        recipes: BTreeMap::from([("prompt".into(), recipe)]),
        applications: BTreeMap::from([("registered:ask".into(), "prompt".into())]),
    }
}

#[test]
fn only_an_application_that_is_kept_from_agents_may_ask() {
    use NamespaceRecipeProfile::{ConfinedX, Native, SharedX};
    let group = ConfinedX { group: GROUP };
    let applications = BTreeMap::from([("ask".into(), application(PROMPT))]);
    let named = |name: &str, policy| chosen(&Ok(name.into()), &applications, &policy).err();
    assert_eq!(named("ask", policy(group, true)), None);
    assert_eq!(named("other", policy(group, true)), Some("not-registered"));
    assert_eq!(named("ask", policy(group, false)), Some("recipe-not-kept"));
    assert_eq!(named("ask", policy(Native, true)), Some("recipe-not-kept"));
    assert_eq!(named("ask", policy(SharedX, true)), Some("recipe-not-kept"));
    assert_eq!(
        named("ask", NamespacePolicyConfig::default()),
        Some("no-recipe")
    );
    let wrong = chosen(&Err("text".into()), &applications, &policy(group, true));
    assert_eq!(wrong.err(), Some("wrong-entry"));
}

struct Login {
    config: PersistentXtermSessionConfig,
    applications: LiveApplicationLaunches,
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    children: Vec<ManagedSessionChild>,
    runtime: std::path::PathBuf,
    socket: std::path::PathBuf,
    _x: (UnixListener, LiveXAuthorityFile),
}

impl Drop for Login {
    fn drop(&mut self) {
        for child in &mut self.children {
            let _ = child.terminate(true);
        }
        let _ = std::fs::remove_dir_all(&self.runtime);
        let _ = std::fs::remove_file(&self.socket);
        for directory in self.socket.ancestors().skip(1).take(2) {
            let _ = std::fs::remove_dir(directory);
        }
    }
}

impl Login {
    fn new(test: u32) -> Self {
        let display = 40_000 + std::process::id() % 10_000 + test;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/fixtures");
        let mut config = PersistentXtermSessionConfig::from_args(&[
            format!("--config={}", root.join("panel_gate_core.kdl").display()),
            format!("--display=:{display}"),
            format!(
                "--desktop-profile={}",
                root.join("mixed_output_probe.kdl").display()
            ),
        ])
        .unwrap();
        assert!(
            PassphrasePrompts::start(&config).is_none(),
            "without the entry"
        );
        let mut snapshot = config.core_config_state.active().clone();
        snapshot.session.namespace_policy =
            policy(NamespaceRecipeProfile::ConfinedX { group: GROUP }, true);
        config.core_config_state = sophia_config::CoreConfigState::from_snapshot(snapshot);
        let layout = socket_directories::SocketDirectoryLayout::prepare(display).unwrap();
        let group = socket_directories::ClientGroup::Confined(GROUP);
        layout.prepare_group(group).unwrap();
        let socket = layout.group_directory(group).join(format!("X{display}"));
        let listener = UnixListener::bind(&socket).unwrap();
        let hosts = [sophia_runtime::PROTECTION_DOMAIN_HOSTNAME.as_bytes()];
        let (cookie, _) = LiveXAuthorityFile::create_with_local_hosts(display, &hosts).unwrap();
        let registry = Arc::new(Mutex::new(NamespaceRegistry::new(31).unwrap()));
        let namespace = registry
            .lock()
            .unwrap()
            .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE);
        let groups = BTreeMap::from([(sophia_protocol::AuthorityListenerId(GROUP), namespace.id)]);
        let auth = factotum::Fixture::with_namespaces(registry.clone());
        let applications = LiveApplicationLaunches::prepare(
            &config,
            registry,
            &groups,
            cookie.path(),
            31,
            None,
            None,
        )
        .unwrap();
        let runtime = std::env::temp_dir().join(format!("s-pass-{display}-{}", std::process::id()));
        std::fs::create_dir(&runtime).unwrap();
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            config,
            applications,
            auth,
            wake: sophia_wake::Wake::new().unwrap(),
            children: Vec::new(),
            runtime,
            socket,
            _x: (listener, cookie),
        }
    }

    fn prompts(&self, program: &str) -> PassphrasePrompts {
        let service = PassphraseService::bind(&self.runtime).unwrap();
        PassphrasePrompts::new(service, application(program))
    }

    /// Turns until a program has started, and its process.
    fn started(&mut self, prompts: &mut PassphrasePrompts, what: &str) -> u32 {
        let mut peer = 0;
        self.turns(prompts, false, what, |_, event| {
            if let Some(ApplicationProcessEvent::Started { peer: started, .. }) = event {
                peer = *started;
            }
            peer != 0
        });
        peer
    }

    /// The owner's turns, until `done`. As the lifecycle, it lets go of a child that has ended.
    fn turns(
        &mut self,
        prompts: &mut PassphrasePrompts,
        refused: bool,
        what: &str,
        mut done: impl FnMut(&[ManagedSessionChild], Option<&ApplicationProcessEvent>) -> bool,
    ) {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            self.auth.tick();
            let mut turn = ApplicationLaunchTurn {
                applications: &mut self.applications,
                authentication: &mut self.auth.coordinator,
                wake: self.wake.notifier(),
            };
            prompts.turn(&self.config, &mut turn, &mut self.children, refused);
            let mut event = None;
            self.children.retain_mut(|child| {
                let now = Instant::now();
                let seen = child.poll(&mut self.auth.coordinator, self.wake.notifier(), now);
                let ended = matches!(
                    seen,
                    Some(ApplicationProcessEvent::Exited(_) | ApplicationProcessEvent::Failed(_))
                );
                event = seen.or(event.take());
                !ended
            });
            if done(&self.children, event.as_ref()) {
                return;
            }
            assert!(Instant::now() < until, "{what}: {}", self.children.len());
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Stands in for gpg-agent: its own pipes, and the connector as its child.
struct Agent {
    says: PipeWriter,
    heard: std::sync::mpsc::Receiver<String>,
    connector: std::thread::JoinHandle<Result<(), String>>,
}

fn agent(runtime: &Path) -> Agent {
    let ((input, says), (hears, output)) = (pipe().unwrap(), pipe().unwrap());
    let runtime = runtime.to_path_buf();
    let connector = std::thread::spawn(move || {
        ask(&runtime, input.as_fd(), output.as_fd()).map_err(|error| error.to_string())
    });
    let (lines, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(hears).lines() {
            let _ = lines.send(line.unwrap());
        }
    });
    Agent {
        says,
        heard,
        connector,
    }
}

impl Agent {
    fn hears(&self) -> String {
        self.heard.recv_timeout(Duration::from_secs(10)).unwrap()
    }
}

fn end_of(peer: u32, end: u32) -> String {
    let path = std::fs::read_link(format!("/proc/{peer}/fd/{end}")).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn the_prompt_talks_to_whoever_asked_and_both_ends_are_seen() {
    let mut login = Login::new(0);
    let mut prompts = login.prompts(PROMPT);
    // The connector runs in this process, whose environment has it.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let mut first = agent(&login.runtime);
    let peer = login.started(&mut prompts, "it starts");
    assert_eq!(
        first.hears(),
        "OK none none",
        "nothing of the connector's environment"
    );
    assert!(end_of(peer, 0).starts_with("pipe:") && end_of(peer, 1).starts_with("pipe:"));
    assert_eq!(
        end_of(peer, 2),
        "/dev/null",
        "no record of what it says there"
    );
    for line in ["GETPIN 1", "GETPIN 2"] {
        writeln!(first.says, "{line}").unwrap();
        assert_eq!(first.hears(), format!("D {line}"));
    }
    writeln!(first.says, "BYE").unwrap();
    login.turns(&mut prompts, false, "it ends", |children, _| {
        children.is_empty()
    });
    assert_eq!(first.hears(), "D BYE");
    // Session holds no copy of the pipe, so that the end arrives.
    let end = first.heard.recv_timeout(Duration::from_secs(10));
    assert_eq!(end, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
    first.connector.join().unwrap().unwrap();

    let second = agent(&login.runtime);
    let peer = login.started(&mut prompts, "the next one starts");
    assert_eq!(second.hears(), "OK none none");
    // As when gpg-agent dies. The program itself would go on for a minute.
    drop(second.says);
    login.turns(&mut prompts, false, "it is ended", |children, _| {
        children.is_empty()
    });
    second.connector.join().unwrap().unwrap();
    login.turns(&mut prompts, false, "its process is gone", |_, _| {
        crate::launch_origin::read_process(peer).is_none()
    });
}

#[test]
fn the_next_prompt_waits_until_nothing_is_left_of_the_last() {
    let mut login = Login::new(3);
    let mut prompts = login.prompts(&format!("trap '' TERM; {PROMPT}"));
    let first = agent(&login.runtime);
    let old = login.started(&mut prompts, "it starts");
    // It holds out until it is killed, 2 s later.
    let monitor = login.children[0].child.process_id().unwrap();
    let monitor = rustix::process::Pid::from_raw(monitor as i32).unwrap();
    rustix::process::kill_process(monitor, rustix::process::Signal::STOP).unwrap();
    // Of two signals that wait, the kernel delivers SIGTERM before SIGSTOP.
    let status = format!("/proc/{}/status", monitor.as_raw_nonzero());
    while !std::fs::read_to_string(&status)
        .unwrap()
        .contains("T (stopped)")
    {
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(first.says);
    first.connector.join().unwrap().unwrap();
    let began = Instant::now();
    let _second = agent(&login.runtime);
    let mut longest = Duration::ZERO;
    let mut peer = 0;
    while peer == 0 {
        let turn = Instant::now();
        login.turns(&mut prompts, false, "the next one starts", |_, event| {
            if let Some(ApplicationProcessEvent::Started { peer: started, .. }) = event {
                peer = *started;
            }
            true
        });
        longest = longest.max(turn.elapsed());
        assert!(began.elapsed() < Duration::from_secs(10), "it never starts");
    }
    assert!(
        crate::launch_origin::read_process(old).is_none(),
        "two at once"
    );
    assert!(began.elapsed() > Duration::from_secs(1), "it held out");
    assert!(
        longest < Duration::from_secs(1),
        "the owner waited {longest:?}"
    );
}

#[test]
fn whoever_gave_up_gets_no_prompt_afterwards() {
    let mut login = Login::new(4);
    let mut prompts = login.prompts(PROMPT);
    let asks = agent(&login.runtime);
    // The owner is late: the connector waits out its limit.
    assert!(asks.connector.join().unwrap().is_err());
    let until = Instant::now() + Duration::from_millis(200);
    login.turns(&mut prompts, false, "nothing starts", |children, _| {
        assert!(children.is_empty());
        Instant::now() > until
    });
    assert!(!prompts.running.load(Ordering::Acquire), "nor is prepared");
    asks.heard.recv().unwrap_err();
}

#[test]
fn nothing_starts_while_the_screen_is_locked() {
    let mut login = Login::new(1);
    let mut prompts = login.prompts(PROMPT);
    let asks = agent(&login.runtime);
    login.turns(&mut prompts, true, "it is refused", |children, _| {
        assert!(children.is_empty());
        asks.connector.is_finished()
    });
    assert!(
        asks.connector
            .join()
            .unwrap()
            .unwrap_err()
            .contains("refused")
    );
    asks.heard.recv().unwrap_err();
}

#[test]
fn every_other_start_is_as_before() {
    let mut login = Login::new(2);
    let app = application("sleep 60");
    let turn = &mut ApplicationLaunchTurn {
        applications: &mut login.applications,
        authentication: &mut login.auth.coordinator,
        wake: login.wake.notifier(),
    };
    let context = crate::diagnostics::application::LaunchContext {
        source: crate::diagnostics::application::LaunchSource::Shortcut,
        transaction: None,
    };
    let cookie = login._x.1.path();
    let child = turn.spawn_registered(&login.config, cookie, &app, context);
    login
        .children
        .push(ManagedSessionChild::new(None, child.unwrap()));
    let mut prompts = login.prompts(PROMPT);
    let peer = login.started(&mut prompts, "it starts");
    let own = |end| end_of(std::process::id(), end);
    assert_eq!(end_of(peer, 0), "/dev/null");
    assert_eq!((end_of(peer, 1), end_of(peer, 2)), (own(1), own(2)));
}

#[test]
fn the_pictures_of_a_window_that_is_kept_from_agents_leave_no_record() {
    let login = Login::new(5);
    let kept = login.applications.kept_groups();
    let [kept] = Vec::from_iter(kept)[..] else {
        panic!("one group is kept");
    };
    let surface = |index| SurfaceId::new(index, 1);
    let admission = |id: u32, namespace| {
        let namespace = sophia_protocol::NamespaceContext::new(
            namespace,
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE,
        );
        let method = sophia_protocol::ClientAuthenticationMethod::PeerCredentials;
        let provenance = sophia_protocol::ClientAuthProvenance::new(method, 1);
        sophia_protocol::ClientAdmissionContext::new(
            sophia_protocol::ClientAdmissionId::from_raw(id.into()),
            namespace.unwrap(),
            provenance.unwrap(),
        )
        .unwrap()
    };
    let other = sophia_protocol::NamespaceId::from_raw(kept.raw() + 1);
    let mut batch = crate::live_session::wm_update_coordinator_batch(TransactionId::from_raw(1));
    for (index, client, namespace) in [
        (
            1,
            sophia_protocol::AuthorityClientId::from_raw(1),
            Some(kept),
        ),
        (
            2,
            sophia_protocol::AuthorityClientId::from_raw(2),
            Some(other),
        ),
        (3, sophia_protocol::AuthorityClientId::from_raw(3), None),
        // Its application has gone, so nobody knows its recipe.
        (4, NativeWindows::ANY_CLIENT, Some(other)),
    ] {
        batch
            .surface_routes
            .push(sophia_protocol::AuthoritySurfaceRouteObservation {
                surface: surface(index),
                client,
                admission: namespace.map(|namespace| admission(index, namespace)),
            });
    }
    let mut routes = AuthorityClientSurfaceRoutes::default();
    routes.observe(&batch).unwrap();
    let recorded = |index| {
        login
            .applications
            .pictures_recorded(&routes, surface(index))
    };
    assert_eq!(
        [1, 2, 3, 4, 5].map(recorded),
        [false, true, false, false, false]
    );
    // Without such a mark in the config every window keeps its records.
    let plain = LiveApplicationLaunches::default();
    assert!(plain.pictures_recorded(&routes, surface(1)));
}
