//! Two protected component processes keep independent stop and replacement
//! custody under real Factotum launch authentication and the production
//! component owner. Each child is this test binary: it authenticates over its
//! inherited relay with the Rust SDK, negotiates shell r10 with owned-ring images,
//! and sends one owned image for an allocation the fixture's supplied
//! placement policy grants. Resource and budget assertions are retained from
//! the socket fixture at ef1f93a53. The same child also parks after an r10
//! negotiation for the production-launched launcher evidence test. Requires
//! nested user namespaces.
use super::*;
use crate::shell_component_connections::content_now_msec;
use crate::test_sdk_image as sdk_image;
use sophia_protocol::shell_files::ShellFileNativeLauncherRecord;
use sophia_protocol::*;
use sophia_runtime::{
    ContentCandidateContext, ContentResourceLease, NativeLauncherCandidateContext,
};
use sophia_shell_client::{
    NativeLauncherObservation, RingUpload, ShellClientOptions, ShellConnection,
};
use std::path::{Path, PathBuf};

const OUTPUT: ContentOutputId = ContentOutputId {
    id: 1,
    generation: 1,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 1,
    generation: 1,
};
const RESOURCE: ContentResourceId = ContentResourceId {
    id: 1,
    generation: 1,
};
const CHILD: &str =
    "shell_component_processes::authentication::tests::custody::protected_custody_child";

/// The descriptor bootstrap that hands the relay to the child as stdin.
struct Bootstrap(PathBuf);

impl Bootstrap {
    fn build() -> Self {
        let target = PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").expect("cargo-slot"));
        let temporary = target.join("tmp");
        std::fs::create_dir_all(&temporary).unwrap();
        // Tests in this process run together, and each removes its own copy.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let binary = temporary.join(format!(
            "t331-component-custody-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        assert!(
            std::process::Command::new("/usr/bin/cc")
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .args([
                    "-std=c99",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-O2"
                ])
                .arg(format!("-DSOPHIA_TEST_CHILD=\"{CHILD}\""))
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/support/lock_rust_bootstrap.c"
                ))
                .arg("-o")
                .arg(&binary)
                .status()
                .unwrap()
                .success()
        );
        Self(binary)
    }
}

impl Drop for Bootstrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn opening(grant: ContentGrant) -> NativeLauncherOpening {
    NativeLauncherOpening {
        grant,
        output: OUTPUT,
        opening: 1,
        catalog_generation: 1,
        state_revision: 1,
    }
}

fn snapshot(native: bool) -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: native.then_some(1),
        output: OUTPUT,
        allocation: ALLOCATION,
        scale_generation: 1,
        scale_numerator: 1,
        scale_denominator: 1,
        role: if native { 3 } else { 1 },
        edge: 1,
        margins: ContentMargins::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 64,
            height: 16,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 64,
            height: 16,
        },
        parent: ContentAllocationId::default(),
        anchor_parent_rect: ContentPixelRect::default(),
        allowed_reservation_extent: if native { 0 } else { 16 },
    }
}

/// One owner pass for a connected child: facts (and the launcher's opening)
/// once, then the supplied placement grant, then resource service.
fn serve(transport: &mut ShellTransportConnection<'_>, native: bool, published: &mut bool) {
    let grant = transport.content_grant().unwrap();
    let now = content_now_msec();
    if !*published {
        transport
            .publish_content_output_facts(
                TransactionId::from_raw(2),
                1,
                vec![ContentOutputFactsEntry {
                    output: OUTPUT,
                    local_width: 64,
                    local_height: 32,
                    scale_numerator: 1,
                    scale_denominator: 1,
                    scale_generation: 1,
                }],
            )
            .unwrap();
        if native {
            transport
                .publish_native_launcher_opening(TransactionId::from_raw(79), opening(grant))
                .unwrap();
        }
        *published = true;
    }
    if native {
        let catalog = ShellApplicationCatalog {
            connection_epoch: grant.connection_epoch,
            generation: 1,
            entries: Vec::new(),
        };
        transport
            .service_native_launcher_content(
                ContentCandidateContext {
                    output: OUTPUT,
                    facts_generation: 1,
                    interaction_generation: 1,
                    allocations: &[],
                },
                NativeLauncherCandidateContext {
                    opening: opening(grant),
                    state_revision: 1,
                    catalog: &catalog,
                },
                now,
            )
            .unwrap();
    } else {
        transport
            .service_content_allocation_requests(&[], now)
            .unwrap();
    }
    if let Some((_, request)) = transport.next_content_allocation_request() {
        transport
            .grant_content_allocation(request.allocation_request_id, snapshot(native), &[])
            .unwrap();
    }
    transport.service_content_resources(now).unwrap();
    transport.poll_io().unwrap();
}

struct Fixture {
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    owner: ShellComponentProcesses,
}

/// Each role holds one owned image ring for its 4 MiB resource limit.
fn image_source_bytes() -> u64 {
    sophia_runtime::OwnedRingGeometry::new(1, 4 * 1024 * 1024)
        .unwrap()
        .source_bytes() as u64
}

/// Both control mappings, charged to the bar's grant from admission. The
/// launcher is offered no control ring. The bar child reports only after it
/// has cut over, so the charge is for a ring in use.
#[cfg(all(
    feature = "panel-control-ring",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
const BAR_CONTROL_BYTES: u64 = 2 * 66_048;
#[cfg(not(all(
    feature = "panel-control-ring",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
)))]
const BAR_CONTROL_BYTES: u64 = 0;

const MIB: u64 = 1024 * 1024;

impl Fixture {
    fn visit(&mut self) -> ComponentProcessVisit {
        self.visit_beside(None)
    }

    /// One owner pass in which only `lost` may fail its turn.
    fn visit_beside(&mut self, lost: Option<ComponentConnectionKey>) -> ComponentProcessVisit {
        self.auth.tick();
        let visit = self.owner.visit_authenticated(
            65536,
            &mut self.auth.coordinator,
            self.wake.notifier(),
            Instant::now(),
        );
        let failures = self.owner.turn_connected();
        assert!(
            failures.iter().flatten().all(|(key, _)| Some(*key) == lost),
            "shell turn failed: {failures:?}"
        );
        visit
    }

    /// Ask the bar's child for one more image and serve it until accepted.
    fn upload_another(
        &mut self,
        bar: ComponentConnectionKey,
        lost: Option<ComponentConnectionKey>,
        reports: &Path,
        id: u64,
    ) {
        let report = reports.join(bar.grant.connection_epoch.to_string());
        let request = report.with_extension(id.to_string());
        std::fs::write(&request, b"").unwrap();
        let resource = ContentResourceId { id, ..RESOURCE };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.visit_beside(lost);
            let accepted = self
                .owner
                .with_connection(bar, |t| {
                    serve(t, false, &mut true);
                    t.lease_content_resource(bar.grant, resource).is_ok()
                })
                .unwrap();
            // The bar takes the request away once its offer is settled: only
            // then may the parent stop it.
            if accepted && !request.exists() {
                return;
            }
            assert!(Instant::now() < deadline, "the bar made no progress");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Drive the actual owner until the child's sealed image is accepted.
    fn receive_resource(
        &mut self,
        key: ComponentConnectionKey,
        reports: &Path,
    ) -> ContentResourceLease {
        let report = reports.join(key.grant.connection_epoch.to_string());
        let mut lease = None;
        let native = key.slot == 1;
        let mut published = false;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let visit = self.visit();
            assert!(
                visit.processes.iter().flatten().all(|event| !matches!(
                    event,
                    ComponentProcessEvent::Failed(..) | ComponentProcessEvent::ProcessRetired(..)
                )),
                "protected component failed: {:?}",
                visit.processes
            );
            for (_, result) in visit.negotiations.into_iter().flatten() {
                result.unwrap();
            }
            if self.owner.phase(key).unwrap() == ComponentConnectionPhase::Connected {
                let leased = self
                    .owner
                    .with_connection(key, |t| {
                        // The authenticated attach was granted content.
                        assert_eq!(t.content_grant(), Some(key.grant));
                        serve(t, native, &mut published);
                        t.lease_content_resource(key.grant, RESOURCE)
                    })
                    .unwrap();
                if lease.is_none() {
                    lease = leased.ok();
                }
            }
            // The SDK must settle its offer before the parent may stop it.
            if std::fs::read(&report).ok().as_deref() == Some(b"settled")
                && let Some(lease) = lease.take()
            {
                assert!(
                    self.owner.process_retained(key),
                    "child exited after settling"
                );
                return lease;
            }
            assert!(Instant::now() < deadline, "sealed image not received");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn until_released(&mut self, keys: &[ComponentConnectionKey]) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while keys.iter().any(|key| self.owner.process_retained(*key)) {
            self.visit();
            assert!(Instant::now() < deadline, "protected component not reaped");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Files shared by a bar and a launcher, each in its own protection domain.
struct Launch {
    bootstrap: Bootstrap,
    executable: PathBuf,
    directory: PathBuf,
    reports: PathBuf,
}

impl Launch {
    fn new(name: &str) -> (Self, Fixture) {
        let directory = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let reports = directory.join("reports");
        std::fs::create_dir_all(&reports).unwrap();
        let auth = factotum::Fixture::new();
        let mut owner = ShellComponentProcesses::new().unwrap();
        for (name, role, audience) in [
            ("bar", ShellComponentRole::Bar, 4),
            ("launcher", ShellComponentRole::ApplicationLauncher, 6),
        ] {
            let slot = owner
                .add(
                    name,
                    role,
                    &directory.join(name),
                    rustix::process::geteuid().as_raw(),
                )
                .unwrap();
            owner
                .authenticate(
                    slot,
                    LaunchPolicy {
                        principal: audience,
                        namespace: 2,
                        audience,
                        role: ProtectionDomainRole::MetadataShell,
                    },
                    name,
                    auth.coordinator.endpoint(),
                )
                .unwrap();
        }
        let launch = Self {
            bootstrap: Bootstrap::build(),
            executable: std::env::current_exe().unwrap(),
            directory,
            reports,
        };
        let fixture = Fixture {
            auth,
            wake: sophia_wake::Wake::new().unwrap(),
            owner,
        };
        (launch, fixture)
    }

    fn prepare(
        &self,
        key: ComponentConnectionKey,
        socket: &Path,
    ) -> Result<ProcessLaunchSpec, String> {
        let domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell])
            .map_err(|e| e.to_string())?
            .path(ProtectionPath::read_only(socket.parent().unwrap()))
            .map_err(|e| e.to_string())?
            .path(ProtectionPath::read_only(&self.executable))
            .map_err(|e| e.to_string())?
            .path(ProtectionPath::read_write(&self.reports))
            .map_err(|e| e.to_string())?;
        let mut spec = ProcessLaunchSpec::new(&self.bootstrap.0)
            .env("SOPHIA_FIXTURE_ROLE", key.slot.to_string())
            .env("SOPHIA_SHELL_SOCKET", "/wrong/retired-endpoint")
            .env("SOPHIA_SHELL_9P_SOCKET", "/wrong/file-endpoint")
            .protection_domain(domain);
        spec.args = vec![
            self.executable.clone().into_os_string(),
            socket.as_os_str().to_owned(),
            self.reports
                .join(key.grant.connection_epoch.to_string())
                .into_os_string(),
        ];
        Ok(spec)
    }
}

const POLICY: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

#[test]
fn a_frozen_then_killed_launcher_leaves_the_protected_bar_in_service() {
    use rustix::process::{Pid, Signal, kill_process};
    let (launch, mut f) = Launch::new("protected-component-loss");
    let prepare = |key: ComponentConnectionKey, socket: &Path| launch.prepare(key, socket);
    let bar = f.owner.start(0, prepare, POLICY).unwrap();
    let menu = f.owner.start(1, prepare, POLICY).unwrap();
    let bar_pixels = f.receive_resource(bar, &launch.reports);
    let menu_pixels = f.receive_resource(menu, &launch.reports);
    let peer = |f: &Fixture, key| {
        let supervisor = f.owner.authenticated_supervisor(key).unwrap();
        assert!(supervisor.protection_evidence().is_some());
        supervisor.peer_id().unwrap()
    };
    let (bar_peer, menu_peer) = (peer(&f, bar), peer(&f, menu));
    assert_ne!(bar_peer, menu_peer);
    let launcher = Pid::from_raw(menu_peer as i32).unwrap();

    kill_process(launcher, Signal::STOP).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !std::fs::read_to_string(format!("/proc/{menu_peer}/stat"))
        .unwrap()
        .rsplit_once(") ")
        .unwrap()
        .1
        .starts_with('T')
    {
        assert!(Instant::now() < deadline, "launcher did not freeze");
        std::thread::yield_now();
    }
    for id in 2..=4 {
        f.upload_another(bar, None, &launch.reports, id);
    }
    // Slow is not lost: a frozen component keeps its connection and grant.
    assert!(f.owner.process_retained(menu));
    assert_eq!(
        f.owner.phase(menu).unwrap(),
        ComponentConnectionPhase::Connected
    );

    kill_process(launcher, Signal::KILL).unwrap();
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while f.owner.process_retained(menu) {
        let visit = f.visit_beside(Some(menu));
        events.extend(visit.processes.into_iter().flatten());
        assert!(Instant::now() < deadline, "killed launcher not reaped");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!events.is_empty(), "the launcher's loss was not reported");
    assert!(events.iter().all(|event| matches!(event,
        ComponentProcessEvent::Failed(key, _) | ComponentProcessEvent::ProcessRetired(key, _)
            if *key == menu)));
    assert_eq!(
        f.owner.phase(menu).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    assert!(f.owner.with_connection(menu, |_| ()).is_err());
    for id in 5..=7 {
        f.upload_another(bar, None, &launch.reports, id);
    }
    assert_eq!(peer(&f, bar), bar_peer, "the bar was restarted");
    assert_eq!(
        f.owner.phase(bar).unwrap(),
        ComponentConnectionPhase::Connected
    );

    // Only the bytes a consumer still holds outlive the launcher.
    let bar_source = image_source_bytes() + BAR_CONTROL_BYTES;
    let held = f.owner.collect();
    assert_eq!((held.active_epochs, held.retired_epochs), (1, 1));
    assert_eq!(held.source_bytes, bar_source);
    assert_eq!(held.reserved_bytes, 24 * MIB + 4 + bar_source);
    assert_eq!(menu_pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    drop(menu_pixels);
    let released = f.owner.collect();
    assert_eq!((released.active_epochs, released.retired_epochs), (1, 0));
    assert_eq!(released.reserved_bytes, 24 * MIB + bar_source);

    f.owner.request_stop(bar).unwrap();
    f.until_released(&[bar]);
    drop(bar_pixels);
    assert!(f.owner.finish_after_backend_drop(()).unwrap().1.quiescent());
    std::fs::remove_dir_all(&launch.directory).unwrap();
}

#[test]
#[ignore = "requires nested user namespaces; run explicitly inside the device-hidden fixture"]
fn two_protected_processes_retain_independent_stop_and_replacement_custody() {
    let (launch, mut f) = Launch::new("protected-component-custody");
    let prepare = |key: ComponentConnectionKey, socket: &Path| launch.prepare(key, socket);
    let bar = f.owner.start(0, prepare, POLICY).unwrap();
    let menu = f.owner.start(1, prepare, POLICY).unwrap();
    assert!(f.owner.authenticated_supervisor(bar).is_none());
    assert_ne!(bar.grant, menu.grant);
    assert!(f.owner.process_retained(bar) && f.owner.process_retained(menu));
    // A spawned but still negotiating component is not in steady service.
    assert_ne!(
        f.owner.phase(bar).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert_eq!(f.owner.steady_supervisors().count(), 0);
    let bar_pixels = f.receive_resource(bar, &launch.reports);
    let menu_pixels = f.receive_resource(menu, &launch.reports);
    let supervisor = f.owner.authenticated_supervisor(bar).unwrap();
    assert!(supervisor.protection_evidence().is_some());
    let mut wrong = bar;
    wrong.grant.content_grant_epoch += 1;
    assert!(f.owner.authenticated_supervisor(wrong).is_none());
    assert_eq!(bar_pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    assert_eq!(f.owner.steady_supervisors().count(), 2);
    let bar_source = image_source_bytes() + BAR_CONTROL_BYTES;
    let menu_source = image_source_bytes();
    let both = f.owner.accounting();
    assert_eq!((both.active_epochs, both.retired_epochs), (2, 0));
    assert_eq!(both.source_bytes, bar_source + menu_source);
    assert_eq!(both.reserved_bytes, 48 * MIB + bar_source + menu_source);
    f.owner.request_stop(menu).unwrap();
    assert!(f.owner.authenticated_supervisor(menu).is_none());
    // The stopped component leaves steady service before it has exited.
    assert_eq!(f.owner.steady_supervisors().count(), 1);
    assert!(f.owner.start(1, prepare, POLICY).is_err());
    f.until_released(&[menu]);
    assert!(f.owner.process_retained(bar));
    assert_eq!(
        f.owner.phase(bar).unwrap(),
        ComponentConnectionPhase::Connected
    );
    // The successor fits beside the live bar by reducing its retiring budget;
    // the old lease stays charged until its consumer releases it.
    let retained = f.owner.collect();
    assert_eq!((retained.active_epochs, retained.retired_epochs), (1, 1));
    // The stopped launcher's image ring is released with its process; its
    // leased four bytes stay charged. The bar keeps its image and control.
    assert_eq!(retained.source_bytes, bar_source);
    assert_eq!(retained.reserved_bytes, 24 * MIB + 4 + bar_source);
    assert_eq!(menu_pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    assert!(f.owner.process_retained(bar));
    let replacement = f.owner.start(1, prepare, POLICY).unwrap();
    assert_ne!(replacement.grant, menu.grant);
    let replacement_pixels = f.receive_resource(replacement, &launch.reports);
    assert!(f.owner.authenticated_supervisor(menu).is_none());
    assert!(f.owner.authenticated_supervisor(replacement).is_some());
    assert_eq!(replacement_pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    let limits = f
        .owner
        .with_connection(replacement, |t| t.content_limits().unwrap().clone())
        .unwrap();
    assert_eq!(limits.max_retiring_bytes, 8 * 1024 * 1024 - 4);
    assert_eq!(limits.max_resident_bytes, 12 * 1024 * 1024);
    let replaced = f.owner.accounting();
    assert_eq!((replaced.active_epochs, replaced.retired_epochs), (2, 1));
    // The replacement launcher is charged one image ring of its own.
    assert_eq!(replaced.source_bytes, bar_source + menu_source);
    assert_eq!(replaced.reserved_bytes, 48 * MIB + bar_source + menu_source);
    assert_eq!(menu_pixels.cpu_bytes().unwrap(), &[1, 2, 3, 255]);
    drop(menu_pixels);
    let released = f.owner.collect();
    assert_eq!(released.retired_epochs, 0);
    assert_eq!(released.source_bytes, bar_source + menu_source);
    assert_eq!(
        released.reserved_bytes,
        48 * MIB - 4 + bar_source + menu_source
    );
    assert!(f.owner.request_stop(menu).is_err());
    for _ in 0..10 {
        // As the owner wait does: poll each steady child's exit descriptor
        // and let the quiet result stand in for this visit's reap.
        let waits: Vec<_> = f
            .owner
            .steady_supervisors()
            .filter_map(|supervisor| Some((supervisor, supervisor.exit_wait()?)))
            .collect();
        let mut fds: Vec<_> = waits.iter().map(|(_, wait)| wait.fd.clone()).collect();
        rustix::event::poll(&mut fds, Some(&rustix::event::Timespec::default())).unwrap();
        for ((supervisor, wait), fd) in waits.iter().zip(&fds) {
            assert!(fd.revents().is_empty());
            supervisor.observe_exit_wait(wait, fd);
        }
        drop((waits, fds));
        f.visit();
        assert!(f.owner.process_retained(replacement));
        assert!(f.owner.process_retained(bar));
        std::thread::sleep(Duration::from_millis(1));
    }
    f.owner.request_stop(bar).unwrap();
    f.owner.request_stop(replacement).unwrap();
    f.until_released(&[bar, replacement]);
    // Teardown returns every image and control charge with the processes;
    // only the two leased resources remain until their consumers drop them.
    let stopped = f.owner.collect();
    assert_eq!((stopped.active_epochs, stopped.retired_epochs), (0, 2));
    assert_eq!((stopped.source_bytes, stopped.reserved_bytes), (0, 8));
    drop((bar_pixels, replacement_pixels));
    let dropped = f.owner.collect();
    assert_eq!((dropped.active_epochs, dropped.retired_epochs), (0, 0));
    assert_eq!((dropped.source_bytes, dropped.reserved_bytes), (0, 0));
    assert!(f.owner.finish_after_backend_drop(()).unwrap().1.quiescent());
    drop(f);
    std::fs::remove_dir_all(&launch.directory).unwrap();
}

#[test]
#[ignore = "requires nested user namespaces; run explicitly inside the device-hidden fixture"]
fn joined_launcher_evidence_requires_exact_current_negotiation() {
    use crate::shell_component_session::ShellComponentSession;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let root =
        std::env::temp_dir().join(format!("joined-launcher-evidence-{}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let binary = root.join("menu/fixture-launcher");
    let selection = sophia_config::ShellComponentConfig {
        id: "menu".into(),
        role: ShellComponentRole::ApplicationLauncher,
        executable: binary.clone(),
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
    let mut owner = ShellComponentSession::prepare(
        &[selection],
        0,
        None,
        &root,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: true,
        },
    )
    .unwrap();
    let namespaces = factotum::namespaces();
    let mut auth = factotum::Fixture::with_namespaces(namespaces.clone());
    owner
        .authenticate(&auth.coordinator, &mut namespaces.lock().unwrap())
        .unwrap();
    // The production launcher supplies --serve and binds only the executable
    // and endpoint directory. Keep the bootstrap and child inside it; this
    // adapter changes the test-harness argv, not the launch authority.
    let bootstrap = Bootstrap::build();
    std::fs::copy(&bootstrap.0, root.join("menu/bootstrap")).unwrap();
    let peer = root.join("menu/peer");
    let current = std::env::current_exe().unwrap();
    if std::fs::hard_link(&current, &peer).is_err() {
        std::fs::copy(&current, &peer).unwrap();
    }
    std::fs::write(
        &binary,
        "#!/bin/sh\nset -eu\n[ \"$#\" -eq 1 ] && [ \"$1\" = --serve ]\nexport SOPHIA_FIXTURE_ROLE=park\nd=\"$(dirname -- \"$0\")\"\nexec \"$d/bootstrap\" \"$d/peer\" \"$SOPHIA_SHELL_9P_SOCKET\" unused\n",
    )
    .unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let outputs = [sophia_engine::HeadlessOutput {
        id: sophia_protocol::OutputId::from_raw(1),
        size: sophia_protocol::Size {
            width: 64,
            height: 64,
        },
        scale: 1,
    }];
    let mut runtime =
        sophia_backend_live::LiveProductionVisualRuntime::new(&outputs, None).unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    let mut poll = |owner: &mut ShellComponentSession| {
        auth.tick();
        owner
            .poll_authenticated(64 * 1024, &mut auth.coordinator, wake.notifier())
            .unwrap()
    };
    owner.set_presentation_available(true).unwrap();
    let mut previous = None;
    let now = Instant::now();
    for scheduled in [now, now + Duration::from_secs(1)] {
        let key = owner
            .start_next(scheduled, |_| true)
            .unwrap()
            .expect("a deliberate stop and reap must preserve the original retry deadline");
        assert!(
            owner.launch_evidence(key).is_err(),
            "spawn is not negotiation"
        );
        if let Some(old) = previous {
            assert!(owner.launch_evidence(old).is_err());
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while owner.phase(key).unwrap() != ComponentConnectionPhase::Connected {
            let visit = poll(&mut owner);
            assert!(visit.processes.iter().all(Option::is_none));
            for (_, result) in visit.negotiations.into_iter().flatten() {
                result.unwrap();
            }
            assert!(Instant::now() < deadline);
        }
        let (role, gpu) = owner.launch_evidence(key).unwrap();
        assert_eq!(role, ShellComponentRole::ApplicationLauncher);
        assert!(gpu.is_none(), "launcher cannot inherit a GPU grant");
        let mut wrong = key;
        wrong.grant.content_grant_epoch += 1;
        assert!(owner.launch_evidence(wrong).is_err());
        // The authenticated launcher keeps its negotiated connection alive and
        // in service until the deliberate stop below.
        for _ in 0..20 {
            let visit = poll(&mut owner);
            assert!(visit.processes.iter().all(Option::is_none));
            assert!(owner.process_retained(key));
            assert!(owner.launch_evidence(key).is_ok());
        }
        owner.stop(key).unwrap();
        assert!(owner.launch_evidence(key).is_err());
        while owner.process_retained(key) {
            poll(&mut owner);
            assert!(Instant::now() < deadline);
        }
        assert_eq!(owner.settle_revocations(Some(&mut runtime)).unwrap(), 1);
        previous = Some(key);
    }
    owner.request_shutdown().unwrap();
    owner.settle_revocations(Some(&mut runtime)).unwrap();
    assert!(owner.finish_after_backend_drop(()).unwrap().1.quiescent());
    drop(owner);
    std::fs::remove_dir_all(root).unwrap();
}

fn next_content(client: &mut ShellConnection) -> ShellContentRecord {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some((_, record)) = client.poll_content().unwrap() {
            return record;
        }
        assert!(Instant::now() < deadline, "missing content record");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The launcher's native observations, in order, until `wanted` accepts one.
fn native_until(
    client: &mut ShellConnection,
    mut wanted: impl FnMut(&NativeLauncherObservation) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        client.poll_io().unwrap();
        if let Some(observation) = client.take_native_launcher_observation().unwrap()
            && wanted(&observation)
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "missing native launcher observation"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// `sdk_image::upload` for the launcher, whose content records arrive on its
/// native-launcher event stream rather than through `poll_content`.
fn native_upload(client: &mut ShellConnection, metadata: RingUpload, pixels: &[u8]) {
    use sophia_shell_client::{ImageAdapterError, ImageChannelState, RingOfferState};
    let deadline = Instant::now() + Duration::from_secs(5);
    while client.image_adapter().unwrap().channel() != Some(ImageChannelState::Ready) {
        client.poll_io().unwrap();
        assert!(Instant::now() < deadline, "image channel not ready");
        std::thread::yield_now();
    }
    let offer = loop {
        match client.image_upload_ring(metadata, pixels, Instant::now()) {
            Ok(offer) => break offer,
            Err(ImageAdapterError::Again | ImageAdapterError::Busy) => {
                client.poll_io().unwrap();
                assert!(Instant::now() < deadline, "ring not ready");
                std::thread::yield_now();
            }
            Err(error) => panic!("ring upload refused: {error:?}"),
        }
    };
    let mut accepted = false;
    loop {
        client.poll_io().unwrap();
        if let Some(observation) = client.take_native_launcher_observation().unwrap()
            && let NativeLauncherObservation::Content(_, ShellContentRecord::ResourceStatus(status)) =
                observation
        {
            assert_eq!(status.resource.id, metadata.resource);
            assert_eq!(status.status, 2, "{status:?}");
            accepted = true;
        }
        let info = client.image_ring_offer(offer).unwrap();
        if accepted && info.state == RingOfferState::Settled {
            break;
        }
        assert!(Instant::now() < deadline, "image not settled: {info:?}");
        std::thread::yield_now();
    }
    client.image_forget(offer).unwrap();
}

#[test]
#[ignore = "parent invokes this child under the protected shell supervisor"]
fn protected_custody_child() {
    use std::os::unix::net::UnixStream;
    let socket = PathBuf::from(std::env::var_os("SOPHIA_TEST_LOCK_SOCKET").unwrap());
    // The owner strips the retired variable and replaces any supplied endpoint.
    assert!(std::env::var_os("SOPHIA_SHELL_SOCKET").is_none());
    assert_eq!(
        std::env::var_os("SOPHIA_SHELL_9P_SOCKET").as_deref(),
        Some(socket.as_os_str())
    );
    let mode = std::env::var("SOPHIA_FIXTURE_ROLE").unwrap();
    // A parked launcher only negotiates; Connected is its parent's evidence.
    let park = mode == "park";
    let native = park || mode == "1";
    eprintln!(
        "custody child role={}",
        if park {
            "parked"
        } else if native {
            "launcher"
        } else {
            "bar"
        }
    );
    let stdin = std::io::stdin();
    rustix::io::fcntl_setfd(&stdin, rustix::io::FdFlags::CLOEXEC).unwrap();
    let relay = UnixStream::from(rustix::io::fcntl_dupfd_cloexec(&stdin, 3).unwrap());
    let role = UnixStream::connect(&socket).unwrap();
    let name: &[u8] = if native { b"launcher" } else { b"bar" };
    let mut auth = sophia_launch_client::Client::over(role, relay, b"shell", name).unwrap();
    while !auth.ready() {
        auth.poll()
            .expect("Rust SDK shell authentication must succeed");
        auth.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let admitted = auth.into_authenticated().unwrap();
    // Bit 13: sealed images, required for every content attach at r9.
    let capabilities = (1 << 15)
        | if native {
            SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG
                | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                | SOPHIA_SHELL_CAPABILITY_CONTENT_DISCRETE_INPUT
                | SOPHIA_SHELL_CAPABILITY_NATIVE_LAUNCHER
        } else {
            SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
        };
    let mut client = ShellConnection::from_attached(
        admitted.role,
        admitted.root,
        ShellClientOptions {
            minimum_revision: 10,
            maximum_revision: 10,
            required_capabilities: capabilities,
            handshake_timeout: Duration::from_secs(5),
        },
    )
    .expect("Rust SDK must continue on the authenticated shell root");
    let welcome = client.welcome();
    assert_eq!(welcome.selected_revision, 10);
    if park {
        // Hold the negotiated connection until Session revokes and reaps it.
        std::thread::sleep(Duration::from_secs(10));
        drop(client);
        drop(admitted.relay);
        return;
    }
    let report = PathBuf::from(std::env::var_os("SOPHIA_TEST_LOCK_REPORT").unwrap());
    let ShellContentRecord::Limits(limits) = next_content(&mut client) else {
        panic!("limits");
    };
    assert_eq!(welcome.connection_epoch, limits.grant.connection_epoch);
    let grant = limits.grant;
    sdk_image::enable(&mut client, socket.parent().unwrap(), &limits);
    // A sealed image names a live allocation, requested once facts exist.
    if native {
        native_until(&mut client, |observation| {
            matches!(
                observation,
                NativeLauncherObservation::Record(ShellFileNativeLauncherRecord {
                    record: ShellNativeLauncherRecord::Opening(_),
                    ..
                })
            )
        });
        client
            .enqueue_native_launcher_tracked(&ShellFileNativeLauncherRecord {
                transaction: TransactionId::from_raw(80),
                record: ShellNativeLauncherRecord::AllocationRequest(
                    NativeLauncherAllocationRequest {
                        grant,
                        output: OUTPUT,
                        opening: 1,
                        request_id: 1,
                        prior: ContentAllocationId::default(),
                        operation: 1,
                        edge: 1,
                        desired_width: 64,
                        desired_height: 16,
                        margins: ContentMargins::default(),
                    },
                ),
            })
            .unwrap();
        native_until(&mut client, |observation| match observation {
            NativeLauncherObservation::Content(_, ShellContentRecord::AllocationResult(result)) => {
                assert_eq!(result.status, 1, "{result:?}");
                true
            }
            _ => false,
        });
    } else {
        while !matches!(
            next_content(&mut client),
            ShellContentRecord::OutputFacts(_)
        ) {}
        client
            .send_content(
                TransactionId::from_raw(80),
                &ShellContentRecord::AllocationRequest(ContentAllocationRequest {
                    grant,
                    output: OUTPUT,
                    allocation_request_id: 1,
                    operation: 1,
                    role: 1,
                    edge: 1,
                    prior: ContentAllocationId::default(),
                    parent: ContentAllocationId::default(),
                    parent_presentation_epoch: 0,
                    anchor_parent_rect: ContentPixelRect::default(),
                    desired_width: 64,
                    desired_height: 16,
                    margins: ContentMargins::default(),
                }),
            )
            .unwrap();
        let ShellContentRecord::AllocationResult(result) = next_content(&mut client) else {
            panic!("allocation result");
        };
        assert_eq!(result.status, 1, "{result:?}");
    }
    let metadata = RingUpload {
        resource: RESOURCE.id,
        resource_generation: RESOURCE.generation,
        output: OUTPUT.id,
        output_generation: OUTPUT.generation,
        allocation: ALLOCATION.id,
        allocation_generation: ALLOCATION.generation,
        topology_generation: 1,
        width: 1,
        height: 1,
    };
    if native {
        native_upload(&mut client, metadata, &[1, 2, 3, 255]);
    } else {
        sdk_image::upload(&mut client, metadata, &[1, 2, 3, 255]);
    }
    // The parent asserts the bar's control charge only for a ring in use.
    #[cfg(all(
        feature = "panel-control-ring",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    if !native {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !client.uses_control_ring() {
            client.poll_io().unwrap();
            assert!(Instant::now() < deadline, "bar control cutover stalled");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    // Only a settled and forgotten offer is reported; the parent's lease waits.
    std::fs::write(&report, b"settled").unwrap();
    // Preserve both owners until Session revokes and reaps this process. The
    // bar meanwhile uploads each further image its parent asks for.
    let end = Instant::now() + Duration::from_secs(10);
    let mut next = RESOURCE.id + 1;
    while Instant::now() < end {
        let request = report.with_extension(next.to_string());
        if !native && request.exists() {
            let another = RingUpload {
                resource: next,
                ..metadata
            };
            sdk_image::upload(&mut client, another, &[1, 2, 3, 255]);
            std::fs::remove_file(&request).unwrap();
            next += 1;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(client);
    drop(admitted.relay);
}
