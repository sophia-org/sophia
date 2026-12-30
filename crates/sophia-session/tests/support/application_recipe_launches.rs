//! Actual Session recipe resource preparation and managed process dispatch.
//! The X listener and scene are supplied; no X setup or pixels are claimed.
#![cfg(test)]
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use crate::namespace_launch::ApplicationProcessEvent;
use sophia_config::namespace_policy::{NamespaceRecipeConfig, NamespaceRecipeProfile};
use std::os::unix::net::UnixListener;

#[test]
fn session_selects_recipe_owners_for_registered_and_desktop_launches() {
    use NamespaceRecipeProfile::{ConfinedX, Native, SharedX};
    for recipe_profile in [SharedX, ConfinedX { group: 7 }, Native] {
        let group = match recipe_profile {
            ConfinedX { group } => Some(group),
            _ => None,
        };
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(28000);
        let display = NEXT.fetch_add(1, Ordering::Relaxed);
        let profile = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/fixtures/mixed_output_probe.kdl");
        let mut config = PersistentXtermSessionConfig::from_args(&[
            format!(
                "--config={}",
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tools/fixtures/panel_gate_core.kdl")
                    .display()
            ),
            format!("--display=:{display}"),
            format!("--desktop-profile={}", profile.display()),
        ])
        .unwrap();
        let recipe = NamespaceRecipeConfig {
            name: "app".into(),
            profile: recipe_profile,
            source: None,
            request: vec![],
            publish: vec![],
            developer_launch: false,
            capture_outputs: vec![],
            services: vec![],
        };
        let policy = NamespacePolicyConfig {
            grants: Default::default(),
            agent_never: Default::default(),
            recipes: BTreeMap::from([("app".into(), recipe)]),
            applications: BTreeMap::from([
                ("registered:sample".into(), "app".into()),
                ("desktop:sample.desktop".into(), "app".into()),
            ]),
        };
        // Supply accepted configuration directly: this join exercises resource
        // capture and process ownership; parser admission has separate tests.
        let mut snapshot = config.core_config_state.active().clone();
        snapshot.session.namespace_policy = policy;
        config.core_config_state = sophia_config::CoreConfigState::from_snapshot(snapshot);
        let layout = socket_directories::SocketDirectoryLayout::prepare(display).unwrap();
        let group_name = group.map_or(
            socket_directories::ClientGroup::Shared,
            socket_directories::ClientGroup::Confined,
        );
        layout.prepare_group(group_name).unwrap();
        let socket = layout
            .group_directory(group_name)
            .join(format!("X{display}"));
        let listener = UnixListener::bind(&socket).unwrap();
        let (cookie, _) = LiveXAuthorityFile::create_with_local_hosts(
            display,
            &[sophia_runtime::PROTECTION_DOMAIN_HOSTNAME.as_bytes()],
        )
        .unwrap();
        let registry = Arc::new(Mutex::new(NamespaceRegistry::new(31).unwrap()));
        let namespace = registry
            .lock()
            .unwrap()
            .create_namespace(
                if group.is_some() {
                    NamespaceProfile::Confined
                } else {
                    NamespaceProfile::ClassicShared
                },
                NamespaceCapabilities::NONE,
            )
            .id;
        let namespaces = BTreeMap::from([(
            group.map_or(
                sophia_protocol::AuthorityListenerId::PRIMARY,
                sophia_protocol::AuthorityListenerId,
            ),
            namespace,
        )]);
        let mut auth = factotum::Fixture::with_namespaces(registry.clone());
        let wake = sophia_wake::Wake::new().unwrap();
        let mut applications = LiveApplicationLaunches::prepare(
            &config,
            registry,
            &namespaces,
            cookie.path(),
            31,
            None,
            None,
        )
        .unwrap();
        let native = recipe_profile == Native;
        let target = &applications.prepared.as_ref().unwrap().targets["app"];
        assert_eq!(target.application.is_some(), native);
        assert_eq!(target.x11.is_none(), native);
        assert_eq!(target.context.id != namespace, native, "one of its own");
        if let Some((endpoint, windows)) = &target.application {
            assert_eq!(windows.images, ImagePath::Unproved);
            assert_ne!(endpoint.service.identity, target.portal.0.service.identity);
        }
        let command = ApplicationLaunchCommand {
            executable: "/usr/bin/bash".into(),
            // Disconnects at the first CONT after the trap is set.
            arguments: [
                "--noprofile",
                "--norc",
                "-c",
                "trap 'eval \"exec $SOPHIA_LAUNCH_AUTH_FD>&-\"' CONT; while :; do sleep 0.01; done",
            ]
            .map(String::from)
            .to_vec(),
            working_directory: None,
            namespace_recipe: None,
        };
        for identity in ["registered:sample", "desktop:sample.desktop"] {
            let child = ApplicationLaunchTurn {
                applications: &mut applications,
                authentication: &mut auth.coordinator,
                wake: wake.notifier(),
            }
            .spawn(
                &config,
                cookie.path(),
                identity,
                &command,
                LaunchContext {
                    source: crate::diagnostics::application::LaunchSource::Catalog,
                    transaction: Some(71),
                },
            )
            .unwrap();
            let mut managed = ManagedSessionChild::new(None, child);
            let occupied = applications.prepared.as_ref().unwrap().service.occupied();
            if occupied != 1 {
                managed.terminate(true).unwrap();
            }
            assert_eq!(
                occupied, 1,
                "selected Session launch must enter namespace custody"
            );
            let activation = sophia_protocol::ShellLauncherActivation {
                connection_epoch: 5,
                catalog_generation: 7,
                request_generation: 8,
                candidate_generation: 9,
                presentation_epoch: 11,
                activation: 12,
                slot: 1,
            };
            managed.shell_launch = Some((TransactionId::from_raw(71), activation));
            assert!(
                managed.shell_outcome(None).is_none(),
                "pending launch cannot report Started"
            );
            assert!(managed.shell_launch.is_some());
            let deadline = Instant::now() + Duration::from_secs(10);
            let application = loop {
                assert!(Instant::now() < deadline, "managed recipe launch deadline");
                auth.tick();
                managed.pump(&mut auth.coordinator, wake.notifier(), Instant::now());
                match managed.poll(&mut auth.coordinator, wake.notifier(), Instant::now()) {
                    Some(event @ ApplicationProcessEvent::Started { peer, .. }) => {
                        assert_eq!(
                            managed.shell_outcome(Some(&event)),
                            Some((
                                TransactionId::from_raw(71),
                                activation,
                                sophia_protocol::ShellLaunchStatus::Started
                            ))
                        );
                        assert!(
                            managed.shell_outcome(Some(&event)).is_none(),
                            "one correlated launch outcome"
                        );
                        break rustix::process::Pid::from_raw(peer as i32).unwrap();
                    }
                    Some(_) => panic!("startup progress must preserve the managed Started event"),
                    None => {}
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert!(
                managed
                    .poll(&mut auth.coordinator, wake.notifier(), Instant::now())
                    .is_none()
            );
            let mut batches = VecDeque::new();
            applications.service_windows(
                Rect::default(),
                None,
                &mut PersistentLiveLayout::default(),
                |_, _| true,
                &mut batches,
            );
            assert!(batches.is_empty(), "it opened no window");
            managed.shell_launch = Some((TransactionId::from_raw(72), activation));
            assert_eq!(
                managed
                    .shell_outcome(Some(&ApplicationProcessEvent::Failed(
                        "supplied failure".into()
                    )))
                    .unwrap()
                    .2,
                sophia_protocol::ShellLaunchStatus::Failed
            );
            assert!(managed.shell_launch.is_none());
            if native {
                let mut launches = SessionLaunchQueue::default();
                let [first, second] = [71, 72].map(|raw| SessionLaunchIntent {
                    transaction: TransactionId::from_raw(raw),
                    application: SessionApplicationId::from_raw(1),
                    placement_classification: None,
                });
                launches.enqueue(first, 0);
                launches.enqueue(second, 0);
                launches.begin_next(true).unwrap();
                managed.launch_transaction = Some(first.transaction);
                assert!(managed.fail_disconnected_admission(&mut launches).is_none());
                assert!(
                    launches.begin_next(true).is_none(),
                    "the first still holds it"
                );
                let failed = loop {
                    assert!(
                        Instant::now() < deadline,
                        "the disconnect frees the admission"
                    );
                    let _ =
                        rustix::process::kill_process(application, rustix::process::Signal::CONT);
                    auth.tick();
                    let event =
                        managed.poll(&mut auth.coordinator, wake.notifier(), Instant::now());
                    assert!(event.is_none(), "the process keeps its time to exit");
                    if let Some(failed) = managed.fail_disconnected_admission(&mut launches) {
                        break failed;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                };
                assert_eq!(failed.intent, first);
                assert!(managed.child.process_id().is_some());
                assert_eq!(launches.begin_next(true), Some(second));
                assert!(managed.fail_disconnected_admission(&mut launches).is_none());
            }
            managed.terminate(true).unwrap();
            while applications.prepared.as_ref().unwrap().service.occupied() != 0 {
                assert!(
                    Instant::now() < deadline,
                    "managed launch retirement deadline"
                );
                auth.tick();
            }
        }
        let mut unprepared = LiveApplicationLaunches::default();
        assert!(
            ApplicationLaunchTurn {
                applications: &mut unprepared,
                authentication: &mut auth.coordinator,
                wake: wake.notifier()
            }
            .spawn(
                &config,
                cookie.path(),
                "registered:sample",
                &command,
                LaunchContext {
                    source: crate::diagnostics::application::LaunchSource::Startup,
                    transaction: None
                }
            )
            .is_err(),
            "selected launch must not fall back when resource preparation is absent"
        );
        drop(listener);
        std::fs::remove_file(socket).unwrap();
    }
}
