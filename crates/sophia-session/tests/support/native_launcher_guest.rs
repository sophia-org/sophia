//! The converted Bemenu as a protected component. Run by
//! tools/probes/t461/linux/pull/launcher.sh in a disposable guest. Real: the
//! process owner, launch authentication, cgroup leaf, intake helper, catalog
//! scan, opening, allocation, demand, admission, focus and input. Supplied: the
//! Factotum fixture and the display. There is no KMS and no scanout.
use super::*;
use crate::live_session::{
    PersistentXtermSessionConfig, PreparedSessionProfile, SessionApplicationSpec,
    SessionLaunchQueue, component_catalog::ComponentCatalog,
    component_service::ComponentPresentation, metadata_shell::component_launch,
    tests::lock_provider_factotum as factotum,
};
use crate::namespace_launch::NativeLimits;
use crate::shell_component_connections::{ComponentConnectionKey, ComponentConnectionPhase};
use crate::shell_component_processes::{ComponentProcessEvent, ShellComponentProcesses};
use sha2::{Digest, Sha256};
use sophia_backend_live::{LiveProductionCpuScene, session_content_fixture::SessionContentFixture};
use sophia_config::{ShellComponentConfig, ShellComponentRole};
use sophia_protocol::{ContentReason, NativeLauncherInputKind};
use sophia_runtime::{ContentResourceLease, ShellContentAdmissionPolicy};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(20);
const ROOT: &str = "/cg/lab";
const BEMENU: &str = "/usr/bin/bemenu-sophia";
const OUTPUT: HeadlessOutput = HeadlessOutput {
    id: OutputId::from_raw(1),
    size: Size {
        width: 1280,
        height: 720,
    },
    scale: 1,
};

/// Another connected output, listed first. The menu never opens there.
const NEIGHBOUR: HeadlessOutput = HeadlessOutput {
    id: OutputId::from_raw(2),
    size: Size {
        width: 1024,
        height: 768,
    },
    scale: 1,
};

#[derive(Clone, Copy)]
enum Launch {
    Wrapped,
    #[cfg(feature = "experimental-linux-shell")]
    Direct,
}

#[cfg(feature = "experimental-linux-shell")]
#[path = "native_pair_guest.rs"]
mod paired;

struct Desktop {
    #[cfg(feature = "experimental-linux-shell")]
    panel: Option<paired::Panel>,
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    owner: ShellComponentProcesses,
    slot: usize,
    launch: component_launch::ShellComponentLaunch,
    catalog: ComponentCatalog,
    launches: SessionLaunchQueue,
    outputs: Vec<HeadlessOutput>,
    display: SessionContentFixture,
    scene: LiveProductionCpuScene,
    root: PathBuf,
}

/// One launched menu, and what it has shown.
struct Menu {
    key: ComponentConnectionKey,
    content: Option<NativeLauncherContentService>,
    frames: Vec<ContentResourceLease>,
    presented: usize,
    end: Instant,
}

fn catalog(
    root: &Path,
    menu: &ShellComponentConfig,
    launch: Launch,
) -> (ComponentCatalog, SessionLaunchQueue) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let write = |name: &str, text: &str| {
        let path = root.join(name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
        path
    };
    let core = write("core.kdl", sophia_config::COMPILED_CORE_CONFIG);
    let profile = write(
        "profile.kdl",
        include_str!("../../../../tools/fixtures/mixed_output_probe.kdl"),
    );
    let mut config = PersistentXtermSessionConfig::from_args(&[
        format!("--config={}", core.display()),
        format!("--desktop-profile={}", profile.display()),
    ])
    .unwrap();
    let mut selected = config.session_profile.candidate().clone();
    selected.components.shell_components.push(menu.clone());
    config.session_profile = PreparedSessionProfile::new(selected).unwrap();
    let names = ["alpha", "xterm"];
    config.application_catalog = Some(sophia_config::ApplicationCatalogConfig {
        name: "apps".into(),
        sources: vec![],
        applications: names.map(String::from).to_vec(),
        terminal: None,
        terminal_arguments: vec![],
    });
    for id in names {
        config.applications.applications.insert(
            id.into(),
            SessionApplicationSpec {
                id: id.into(),
                // Only the catalog is exercised, never an application launch.
                executable: match launch {
                    Launch::Wrapped => "/proc/self/exe",
                    #[cfg(feature = "experimental-linux-shell")]
                    Launch::Direct => "/owner",
                }
                .into(),
                arguments: vec![],
                placement_classification: None,
            },
        );
    }
    let mut catalog = ComponentCatalog::default();
    let mut launches = SessionLaunchQueue::default();
    let end = Instant::now() + LIMIT;
    while !catalog
        .visit_scan(&config, &mut launches, Path::new("/nonexistent"))
        .unwrap()
    {
        assert!(Instant::now() < end, "catalog scan");
        std::thread::sleep(Duration::from_millis(1));
    }
    (catalog, launches)
}

impl Desktop {
    fn new(launch: Launch) -> Self {
        let root = std::env::temp_dir().join("native-launcher");
        std::fs::create_dir(&root).unwrap();
        let menu = ShellComponentConfig {
            id: "menu".into(),
            role: ShellComponentRole::ApplicationLauncher,
            executable: BEMENU.into(),
            config: None,
            reservation: None,
            gpu: sophia_config::ShellGpuMode::Denied,
            transport: sophia_config::ShellTransportSelection::NineP2000L,
            services: Vec::new(),
            service_actions: Vec::new(),
            pointer: Default::default(),
            each_output: false,
            preferred_output: None,
        };
        let (catalog, launches) = catalog(&root, &menu, launch);
        let auth = factotum::Fixture::new();
        let mut owner = ShellComponentProcesses::new().unwrap();
        owner
            .select_native_pixels(NativeLimits::open(ROOT.into()).unwrap())
            .unwrap();
        let slot = owner
            .add_with_transport(
                &menu.id,
                menu.role,
                &root.join(&menu.id),
                rustix::process::geteuid().as_raw(),
                menu.transport,
            )
            .unwrap();
        owner
            .authenticate(
                slot,
                crate::launch_authentication::LaunchPolicy {
                    principal: 6,
                    namespace: 2,
                    audience: 6,
                    role: sophia_runtime::ProtectionDomainRole::MetadataShell,
                },
                "launcher",
                auth.coordinator.endpoint(),
            )
            .unwrap();
        Self {
            #[cfg(feature = "experimental-linux-shell")]
            panel: None,
            auth,
            wake: sophia_wake::Wake::new().unwrap(),
            owner,
            slot,
            launch: component_launch::ShellComponentLaunch::new(menu, None, None).unwrap(),
            catalog,
            launches,
            outputs: vec![NEIGHBOUR, OUTPUT],
            display: SessionContentFixture::new(&[NEIGHBOUR, OUTPUT]).unwrap(),
            scene: LiveProductionCpuScene::new(OUTPUT.size),
            root,
        }
    }

    fn start(&mut self, backend: Launch) -> Menu {
        let launch = &self.launch;
        let policy = ShellContentAdmissionPolicy::Granted {
            discrete_input: true,
        };
        let key = match backend {
            Launch::Wrapped => self.owner.start(
                self.slot,
                |key, socket| {
                    let (spec, gpu) = launch.prepare(key, socket).map_err(|e| e.to_string())?;
                    assert!(gpu.is_none());
                    Ok(spec)
                },
                policy,
            ),
            #[cfg(feature = "experimental-linux-shell")]
            Launch::Direct => self.owner.start_linux_shell(self.slot, launch, policy),
        }
        .unwrap();
        Menu {
            key,
            content: None,
            frames: Vec::new(),
            presented: 0,
            end: Instant::now() + LIMIT,
        }
    }

    /// One owner pass in Session's order. The error is this component's own.
    fn turn(&mut self, menu: &mut Menu) -> Result<(), String> {
        assert!(
            Instant::now() < menu.end,
            "menu stalled: frames={} presented={} phase={:?}",
            menu.frames.len(),
            menu.presented,
            self.owner.phase(menu.key)
        );
        self.auth.tick();
        let visit = self.owner.visit_authenticated(
            64 * 1024,
            &mut self.auth.coordinator,
            self.wake.notifier(),
            Instant::now(),
        );
        for (key, result) in visit.negotiations.into_iter().flatten() {
            let welcome = result.map_err(|e| format!("negotiation: {e}"))?;
            #[cfg(feature = "experimental-linux-shell")]
            if self.panel.as_ref().is_some_and(|panel| panel.key == key) {
                assert_eq!(welcome.selected_revision, 19);
                continue;
            }
            assert_eq!(key, menu.key);
            assert_eq!(
                (welcome.selected_revision, welcome.capabilities),
                (19, 0x1000_09a0)
            );
        }
        for event in visit.processes.into_iter().flatten() {
            if let ComponentProcessEvent::Failed(_, error) = event {
                return Err(format!("process: {error}"));
            }
        }
        if self.owner.phase(menu.key).unwrap() != ComponentConnectionPhase::Connected {
            return Ok(());
        }
        if let Some((_, error)) = self.owner.turn_connected().into_iter().flatten().next() {
            return Err(format!("wire: {error}"));
        }
        #[cfg(feature = "experimental-linux-shell")]
        if let Some(panel) = &mut self.panel
            && self.owner.phase(panel.key).unwrap() == ComponentConnectionPhase::Connected
        {
            self.owner.draw_guest_panel(
                panel.key,
                (
                    OUTPUT.size.width.try_into().unwrap(),
                    OUTPUT.size.height.try_into().unwrap(),
                ),
                &mut panel.published,
                &mut panel.digests,
            );
        }
        let (catalog, display) = (&mut self.catalog, &mut self.display);
        catalog
            .reconcile_connections(&[menu.key.grant], &mut self.launches)
            .unwrap();
        catalog.settle_open_request(display.runtime(), ComponentPresentation::Active);
        let outputs = &self.outputs;
        let bounds = crate::live_session::wm_output_bounds(outputs);
        let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
        let scene = &self.scene;
        let mut stage = "publish";
        self.owner
            .with_connection(menu.key, |wire| -> ServiceResult<()> {
                if menu.content.is_none() {
                    menu.content = Some(NativeLauncherContentService::new(wire)?);
                }
                let content = menu.content.as_mut().unwrap();
                let complete = catalog.publish(wire)?;
                wire.poll_io()?;
                if !complete {
                    return Ok(());
                }
                if let Some(lease) = content.show_on_fixture(wire, catalog, display)? {
                    menu.frames.push(lease);
                }
                let waiting = content.content.pending.len();
                catalog.service_open_content(
                    content,
                    wire,
                    display.runtime_mut(),
                    scene,
                    None,
                    outputs,
                    &bounds,
                    root,
                    &mut stage,
                )?;
                menu.presented += waiting - content.content.pending.len();
                Ok(())
            })
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{stage}: {e}"))
    }

    fn until(&mut self, menu: &mut Menu, done: impl Fn(&Menu) -> bool) {
        while !done(menu) {
            self.turn(menu).unwrap();
        }
    }

    /// Opens the menu and types one letter, so that it draws twice.
    fn show_two(&mut self, menu: &mut Menu) {
        let shown = menu.presented;
        assert!(self.catalog.queue_open(OUTPUT.id));
        self.until(menu, |menu| menu.presented == shown + 1);
        let mut focus = None;
        while focus.is_none() {
            self.turn(menu).unwrap();
            focus = self
                .owner
                .with_connection(menu.key, |wire| wire.native_launcher_focus())
                .unwrap();
        }
        let clock = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
        let now = clock.tv_sec as u64 * 1_000_000 + clock.tv_nsec as u64 / 1_000;
        let transaction = self.catalog.mint_transaction().unwrap();
        self.owner
            .with_connection(menu.key, |wire| {
                let content = menu.content.as_mut().unwrap();
                assert!(
                    content
                        .queue_input(
                            wire,
                            focus.unwrap(),
                            transaction,
                            NativeLauncherInputKind::Text,
                            "x",
                            now,
                        )
                        .unwrap()
                );
            })
            .unwrap();
        self.until(menu, |menu| menu.presented == shown + 2);
    }

    /// Closes the opening through the protocol and waits until the client has
    /// let go of it. The process and its connection stay up.
    fn dismiss(&mut self, menu: &mut Menu) {
        let transaction = self.catalog.mint_transaction().unwrap();
        let display = &mut self.display;
        self.owner
            .with_connection(menu.key, |wire| {
                let content = menu.content.as_mut().unwrap();
                let opening = wire.native_launcher_state().unwrap().0;
                content
                    .begin_close(wire, opening, transaction, ContentReason::Cancelled)
                    .unwrap();
                // Production removes the picture through KMS. Here the fixture
                // shows a frame without it, so nothing submitted is left.
                display
                    .runtime_mut()
                    .revoke_shell_content_retirement_claims(content.grant);
                assert!(display.retry().unwrap());
                display.simulate_submit(OUTPUT.id);
                display.simulate_completion(OUTPUT.id);
                content.submitted = None;
            })
            .unwrap();
        // A held picture would keep the old opening from settling.
        menu.frames.clear();
        menu.end = Instant::now() + LIMIT;
        loop {
            self.turn(menu).unwrap();
            let settled = self
                .owner
                .with_connection(menu.key, |wire| {
                    let closed = wire.native_launcher_closed_opening();
                    closed.is_some_and(|old| wire.closed_native_owners_settled(old).unwrap())
                })
                .unwrap();
            if settled {
                break;
            }
        }
    }

    fn supervisor_pids(&self, menu: &Menu) -> (u32, u32) {
        let process = self.owner.authenticated_supervisor(menu.key).unwrap();
        (process.child_id().unwrap(), process.peer_id().unwrap())
    }

    fn reap(&mut self, menu: &mut Menu) {
        while self.owner.process_retained(menu.key) {
            // The wire may end before the exit is seen.
            let _ = self.turn(menu);
        }
        assert_eq!(
            self.owner.phase(menu.key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        self.catalog
            .reconcile_connections(&[], &mut self.launches)
            .unwrap();
        self.display
            .runtime_mut()
            .revoke_shell_content_retirement_claims(menu.key.grant);
        self.owner
            .settle_retired_presentations(self.display.runtime());
        self.owner.collect();
    }
}

impl NativeLauncherContentService {
    /// Production submits to KMS. Take the admitted candidate first, through the
    /// same admission, projection and pending record, and complete its flip.
    fn show_on_fixture(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        catalog: &ComponentCatalog,
        display: &mut SessionContentFixture,
    ) -> ServiceResult<Option<ContentResourceLease>> {
        let Some((opening, state_revision)) = wire.native_launcher_state() else {
            return Ok(None);
        };
        if self.content.facts_generation == 0 || self.closing.is_some() {
            return Ok(None);
        }
        let allocations = wire.content_allocation_snapshots();
        let context = ContentCandidateContext {
            output: opening.output,
            facts_generation: self.content.facts_generation,
            interaction_generation: 1,
            allocations: &allocations,
        };
        let current = NativeLauncherCandidateContext {
            opening,
            state_revision,
            catalog: catalog
                .publication(self.grant)
                .and_then(|p| p.published())
                .ok_or("catalog")?
                .wire(),
        };
        let now = self.content.now_msec();
        wire.service_native_launcher_content(context, current, now)?;
        let Some((_, generation)) = wire.next_content_submission_for(|o| o == opening.output)
        else {
            return Ok(None);
        };
        let bundle = wire.begin_native_launcher_submission(generation, context, current, now)?;
        let [placement] = bundle.placements.as_slice() else {
            return Err("one placement expected".into());
        };
        let lease = bundle
            .resource(placement.resource)
            .ok_or("image lease")?
            .clone();
        super::super::reconnect_fixture::prepare_on(
            &mut self.content,
            wire,
            display,
            &[OUTPUT],
            bundle,
        );
        self.submitted = Some(generation);
        display.simulate_submit(OUTPUT.id);
        display.simulate_completion(OUTPUT.id);
        Ok(Some(lease))
    }
}

/// A menu of text: the allocated size, with many shades from glyph edges.
fn check_picture(lease: &ContentResourceLease) -> String {
    let image = lease.description();
    assert_eq!(image.width_px, 640);
    assert!((64..=320).contains(&image.height_px));
    let bytes = lease.cpu_bytes().unwrap();
    assert_eq!(bytes.len(), (image.width_px * image.height_px * 4) as usize);
    let shades: std::collections::BTreeSet<_> = bytes.as_chunks::<4>().0.iter().collect();
    assert!(shades.len() > 16, "no text: {} shades", shades.len());
    // Bemenu fills its rows and leaves the space below them transparent.
    assert_eq!(bytes[3], 255);
    assert!(shades.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
    format!("{:x}", Sha256::digest(bytes))
}

fn leaf(name: &str, file: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(name).join(file)).unwrap()
}

#[test]
#[ignore = "requires launcher.sh: Bemenu, a font, sophia-intake and a fresh /cg/lab in a guest"]
fn guest_bemenu_opens_draws_and_exits() {
    exercise_menu(Launch::Wrapped);
}

#[cfg(feature = "experimental-linux-shell")]
#[test]
#[ignore = "requires packaged launcher in a fresh disposable guest without Bubblewrap"]
fn direct_pull_menu_opens_draws_and_exits() {
    exercise_menu(Launch::Direct);
}

fn exercise_menu(launch: Launch) {
    let mut desktop = Desktop::new(launch);
    let mut expected = None;
    // The first process has a second output beside its own, the next does not.
    for (name, openings, outputs) in [("p1", 2, vec![NEIGHBOUR, OUTPUT]), ("p2", 1, vec![OUTPUT])] {
        desktop.outputs = outputs;
        let mut menu = desktop.start(launch);
        let mut process = None;
        for opening in 1..=openings {
            desktop.show_two(&mut menu);
            let (wrapper, inner) = desktop.supervisor_pids(&menu);
            match launch {
                Launch::Wrapped => assert_ne!(wrapper, inner),
                #[cfg(feature = "experimental-linux-shell")]
                Launch::Direct => {
                    assert_eq!(wrapper, inner);
                    assert_eq!(leaf(name, "cgroup.procs").trim(), inner.to_string());
                }
            }
            assert_eq!(*process.get_or_insert((wrapper, inner)), (wrapper, inner));
            let members = leaf(name, "cgroup.procs");
            for pid in [wrapper, inner] {
                assert!(members.lines().any(|line| line == pid.to_string()));
            }
            let digests: Vec<_> = menu.frames.iter().map(check_picture).collect();
            assert_eq!(digests.len(), 2);
            assert_ne!(digests[0], digests[1], "typing changes the picture");
            println!(
                "native-launcher leaf={name} opening={opening} first={} second={}",
                &digests[0][..16],
                &digests[1][..16],
            );
            // A new opening and a new process both start from the same menu.
            assert_eq!(*expected.get_or_insert(digests.clone()), digests);
            if opening < openings {
                desktop.dismiss(&mut menu);
            }
        }
        let held = menu.frames[0].clone();
        let inner = process.unwrap().1;
        let end = if openings == 2 {
            desktop.owner.request_logout(menu.key).unwrap();
            assert_eq!(
                desktop.owner.phase(menu.key).unwrap(),
                ComponentConnectionPhase::Revoked
            );
            assert!(desktop.owner.with_connection(menu.key, |_| ()).is_err());
            desktop.owner.request_logout(menu.key).unwrap();
            "logout"
        } else {
            desktop.owner.request_stop(menu.key).unwrap();
            "stopped"
        };
        desktop.reap(&mut menu);
        // The wrapper may go first. Then PID 1 reaps the client.
        let inner = PathBuf::from(format!("/proc/{inner}"));
        let orphan = inner.exists();
        #[cfg(feature = "experimental-linux-shell")]
        if matches!(launch, Launch::Direct) {
            assert!(!orphan, "direct child left behind");
        }
        let limit = Instant::now() + Duration::from_secs(2);
        while inner.exists() {
            assert!(Instant::now() < limit, "the client outlives its wrapper");
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("native-launcher leaf={name} end={end} orphan={orphan}");
        assert_eq!(
            check_picture(&held),
            expected.as_ref().unwrap()[0],
            "a held picture outlives its process"
        );
        assert_eq!(leaf(name, "cgroup.procs"), "");
    }
    let mut failures = Vec::new();
    desktop.catalog.stop(&mut desktop.launches, &mut failures);
    assert!(failures.is_empty(), "{failures:?}");
    let _ = std::fs::remove_dir_all(&desktop.root);
}
