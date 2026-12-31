use super::*;

const INPUT: ShellContentAdmissionPolicy = ShellContentAdmissionPolicy::Granted {
    discrete_input: true,
};

#[test]
fn refuses_before_preparation_without_auth_input_or_a_bar() {
    let launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
    let (mut owner, directory) = owner(&launches);
    let dock = owner
        .add(
            "dock",
            ShellComponentRole::Dock,
            &directory.with_extension("dock"),
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
    let reject = |_, _: &Path| panic!("invalid sheet reached preparation");
    for policy in [
        ShellContentAdmissionPolicy::Unavailable,
        ShellContentAdmissionPolicy::Denied,
        ShellContentAdmissionPolicy::Granted {
            discrete_input: false,
        },
    ] {
        assert!(owner.start_panel_sheet(0, reject, policy).is_err());
    }
    assert!(
        owner
            .start_panel_sheet(MAX_SHELL_COMPONENTS, reject, INPUT)
            .is_err()
    );
    owner.slots[dock].authentication = owner.slots[0].authentication.take();
    assert!(owner.start_panel_sheet(0, reject, INPUT).is_err());
    assert!(owner.start_panel_sheet(dock, reject, INPUT).is_err());
    for slot in [0, dock] {
        assert_eq!(owner.attempt(slot), None);
        assert!(
            owner
                .connections
                .socket_path(slot)
                .unwrap()
                .ends_with("shell.sock")
        );
    }
}

#[test]
fn failed_preparation_closes_the_reserved_sheet_and_restores_ordinary_start() {
    let launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
    let (mut owner, directory) = owner(&launches);
    let mut prepared = None;
    let error = owner
        .start_panel_sheet(
            0,
            |key, path| {
                prepared = Some(key);
                assert_eq!(path, directory.join("t533.9p"));
                Err("prepare refused".into())
            },
            INPUT,
        )
        .unwrap_err();
    assert!(error.contains("prepare refused"));
    let key = prepared.unwrap();
    assert_eq!(owner.attempt(0), Some(key));
    assert_eq!(owner.phase(key).unwrap(), ComponentConnectionPhase::Revoked);
    assert!(!owner.process_retained(key));
    assert!(!owner.connections.sheet_selected(key));
    assert!(!directory.join("t533.9p").exists());
    let next = start(&mut owner);
    assert_ne!(key.grant, next.grant);
    assert_eq!(
        owner.connections.socket_path(0).unwrap(),
        directory.join("shell.sock")
    );
    assert!(!owner.connections.sheet_selected(next));
    owner.request_stop(next).unwrap();
}

#[test]
fn selected_sheet_retains_pending_authentication_until_stop_is_serviced() {
    let mut launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
    let (mut owner, _) = owner(&launches);
    let key = owner
        .start_panel_sheet(
            0,
            |_, _| {
                Ok(
                    ProcessLaunchSpec::new("/nonexistent-sheet").protection_domain(
                        ProtectionDomainSpec::linux_namespace([
                            ProtectionDomainRole::MetadataShell,
                        ])
                        .unwrap(),
                    ),
                )
            },
            INPUT,
        )
        .unwrap();
    assert!(owner.connections.sheet_selected(key));
    let requested = |owner: &ShellComponentProcesses| {
        let auth = owner.slots[0].authentication.as_ref().unwrap();
        auth.pending.as_ref().unwrap().retain_sheet_authority
    };
    assert!(requested(&owner));
    assert!(owner.take_sheet_authority(key).is_none());
    assert_eq!(
        owner.phase(key).unwrap(),
        ComponentConnectionPhase::Reserved
    );
    assert!(owner.slots[0].process.is_none());
    owner.request_stop(key).unwrap();
    assert!(owner.process_retained(key));
    assert!(owner.take_sheet_authority(key).is_none());
    assert!(owner.start_panel_sheet(0, |_, _| panic!(), INPUT).is_err());
    assert!(
        owner
            .connections
            .socket_path(0)
            .unwrap()
            .ends_with("shell.sock")
    );
    let wake = sophia_wake::Wake::new().unwrap();
    owner.visit_authenticated(65536, &mut launches, wake.notifier(), Instant::now());
    assert!(!owner.process_retained(key));
    assert!(owner.slots[0].process.is_none());
    let next = start(&mut owner);
    assert!(!requested(&owner));
    assert!(owner.take_sheet_authority(key).is_none());
    assert!(owner.take_sheet_authority(next).is_none());
    owner.request_stop(next).unwrap();
}

#[test]
fn sheet_budget_refusal_cancels_the_listener_without_retaining_an_attempt() {
    let launches = LaunchCoordinator::new(Default::default(), factotum::namespaces());
    let (mut owner, directory) = owner(&launches);
    let old = owner.reserve_start(0).unwrap();
    // A 12 MiB source leaves less than the 16 MiB minimum in the bar's 24 MiB allowance.
    let pin = owner.connections.hold_sheet_predecessor_source(old);
    owner.request_stop(old).unwrap();
    let before = owner.collect();
    assert_eq!((before.active_epochs, before.retired_epochs), (0, 1));

    let error = owner
        .start_panel_sheet(
            0,
            |_, _| panic!("refused reservation reached preparation"),
            INPUT,
        )
        .unwrap_err();
    assert_eq!(
        crate::component_start_cause::classify(&error).as_str(),
        "content_budget"
    );
    assert_eq!(owner.attempt(0), Some(old));
    assert_eq!(owner.phase(old).unwrap(), ComponentConnectionPhase::Revoked);
    assert!(!owner.process_retained(old));
    assert_eq!(owner.collect(), before);
    assert!(!directory.join("t533.9p").exists());
    assert_eq!(
        owner.connections.socket_path(0).unwrap(),
        directory.join("shell.sock")
    );
    assert!(directory.join("shell.sock").exists());

    drop(pin);
    assert!(owner.collect().quiescent());
    let next = start(&mut owner);
    assert_eq!(next.grant.connection_epoch, old.grant.connection_epoch + 2);
    assert_eq!(
        next.grant.content_grant_epoch,
        old.grant.content_grant_epoch + 2
    );
    assert!(!owner.connections.sheet_selected(next));
    owner.request_stop(next).unwrap();
}

#[test]
fn sheet_authority_can_cross_worker_threads() {
    fn require_send_sync<T: Send + Sync>() {}
    require_send_sync::<crate::launch_authentication::WorkerAuthority>();
}
