//! Exact application selection joined to real namespace launch custody.
//! X listeners and cookies are supplied; no X setup or pixels are claimed.
#![cfg(test)]
use super::*;
use crate::namespace_launch::tests::Fixture;
use sophia_config::namespace_policy::NamespaceRecipeConfig;
use sophia_protocol::{
    NamespaceCapabilities,
    namespace_view::{ServiceAvailability, ServiceReference},
};
use std::os::unix::{
    fs::{DirBuilderExt, OpenOptionsExt},
    net::UnixListener,
};
use std::time::Duration;

#[path = "namespace_x_protocol_lifetime.rs"]
mod protocol_lifetime;

fn policy(profile: NamespaceRecipeProfile) -> NamespacePolicyConfig {
    NamespacePolicyConfig {
        grants: Default::default(),
        agent_never: Default::default(),
        recipes: BTreeMap::from([(
            "app".into(),
            NamespaceRecipeConfig {
                name: "app".into(),
                profile,
                source: None,
                request: vec![],
                publish: vec![],
                developer_launch: false,
                capture_outputs: vec![],
                services: vec![],
            },
        )]),
        applications: BTreeMap::from([
            ("registered:browser".into(), "app".into()),
            ("desktop:example.desktop".into(), "app".into()),
        ]),
    }
}
fn command() -> ApplicationLaunchCommand {
    ApplicationLaunchCommand {
        executable: "/usr/bin/sleep".into(),
        arguments: vec!["30".into()],
        working_directory: None,
        namespace_recipe: None,
    }
}
fn endpoint(identity: u64, interface: &str, protocol: EndpointProtocol) -> ApprovedEndpoint {
    ApprovedEndpoint {
        service: ServiceReference {
            identity,
            generation: 1,
            interface: interface.into(),
            protocol,
            version: 1,
        },
        audience: identity,
        availability: ServiceAvailability::Available,
    }
}
fn target(f: &Fixture, group: Option<u32>) -> (RecipeLaunchTarget, UnixListener) {
    let context = f
        .service
        .registry
        .lock()
        .unwrap()
        .namespace(NamespaceId::from_raw(2))
        .unwrap();
    let directory = f.root.join("group");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .unwrap();
    let listener = UnixListener::bind(directory.join("X77")).unwrap();
    let cookie = f.root.join("cookie");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&cookie)
        .unwrap();
    let x = RecipeXTarget::capture(
        context,
        group,
        endpoint(11, "x11", EndpointProtocol::X11).service,
        &ConfinedXApplicationLaunch {
            executable: "/usr/bin/sleep".into(),
            args: vec![],
            group_directory: directory,
            cookie_file: cookie,
            display_number: 77,
        },
    )
    .unwrap();
    (
        RecipeLaunchTarget {
            context,
            principal: 19,
            x11: Some(Arc::new(x)),
            inspection: None,
            application: None,
            services: None,
            portal: (
                endpoint(4, "portal-client", EndpointProtocol::NineP2000L),
                Arc::new(PortalObjectRecipient::new(context.id)),
            ),
            host_control: None,
            host_inspection: None,
        },
        listener,
    )
}

#[test]
fn the_sandbox_taken_anew_at_a_start_is_the_one_from_login() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let (target, _listener) = target(&f, Some(7));
    let x11 = target.x11.unwrap();
    // The host's font directories are the only part that can change, and they did not.
    assert_eq!(x11.verify().unwrap(), x11.domain);
}

#[test]
fn recipe_selection_is_automatic_and_cannot_be_replaced_by_metadata() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let set = ApplicationRecipeSet::load(
        &policy(NamespaceRecipeProfile::ConfinedX { group: 7 }),
        &f.root,
    )
    .unwrap();
    for identity in ["registered:browser", "desktop:example.desktop"] {
        let mut command = command();
        assert_eq!(
            set.application(identity, &command)
                .unwrap()
                .unwrap()
                .policy()
                .name,
            "app"
        );
        command.namespace_recipe = Some("unapproved".into());
        assert!(
            set.application(identity, &command).is_err(),
            "metadata must not replace the selected application recipe"
        );
    }
    assert!(
        set.application("registered:other", &command())
            .unwrap()
            .is_none()
    );
    let mut requested = command();
    requested.namespace_recipe = Some("app".into());
    assert!(set.application("registered:other", &requested).is_err());
    assert!(
        set.developer("app").is_err(),
        "developer launch is disabled by default"
    );
}

#[test]
fn selected_x_applications_enter_the_common_supervisor_and_keep_their_group() {
    for group in [None, Some(7)] {
        let profile = if group.is_some() {
            NamespaceProfile::Confined
        } else {
            NamespaceProfile::ClassicShared
        };
        let mut f = Fixture::with_profile(profile);
        let (target, _listener) = target(&f, group);
        let profile = group.map_or(NamespaceRecipeProfile::SharedX, |group| {
            NamespaceRecipeProfile::ConfinedX { group }
        });
        let set = ApplicationRecipeSet::load(&policy(profile), &f.root).unwrap();
        let command = command();
        let selected = set
            .application("registered:browser", &command)
            .unwrap()
            .unwrap();
        let resolved = target.resolve(selected, &command).unwrap();
        assert_eq!(
            resolved.request.launch.protection_domain.is_some(),
            group.is_some()
        );
        assert_eq!(resolved.request.approved["x-group"].service.identity, 11);
        assert!(resolved.request.launch.null_stdin);
        assert!(resolved.request.launch.process_group);
        let mut app = resolved
            .start(
                &f.service,
                &mut f.auth.coordinator,
                f.wake.notifier(),
                Instant::now(),
                crate::diagnostics::application::LaunchContext {
                    source: crate::diagnostics::application::LaunchSource::Catalog,
                    transaction: Some(31),
                },
            )
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let (process, peer) = loop {
            assert!(
                Instant::now() < deadline,
                "selected application activation deadline"
            );
            f.auth.tick();
            match app.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now()) {
                Some(ApplicationProcessEvent::Started { process, peer }) => break (process, peer),
                None => {}
                Some(ApplicationProcessEvent::Failed(reason)) => {
                    panic!("selected application: {reason}")
                }
                _ => panic!("selected application ended before activation"),
            }
        };
        let owner = app.launch_identity().unwrap();
        assert_eq!(owner.pid, process);
        assert_eq!(app.process_id(), Some(process));
        let program = crate::launch_origin::read_process(peer).unwrap();
        if group.is_some() {
            // The launch gate names the outer monitor. Only its child can authenticate.
            assert_ne!(process, peer);
            assert_eq!(program.parent, process);
        } else {
            assert_eq!(program.identity, owner);
        }
        assert!(app.cancel_namespace());
        f.reclaimed();
        for identity in [owner, program.identity] {
            assert!(
                crate::launch_origin::read_process(identity.pid)
                    .is_none_or(|current| current.identity != identity),
                "launch slot released while {identity:?} still exists"
            );
        }
    }
}

#[test]
fn selection_refuses_foreign_groups_owners_and_ungranted_participation() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let (mut target, _listener) = target(&f, Some(7));
    let command = command();
    let other = ApplicationRecipeSet::load(
        &policy(NamespaceRecipeProfile::ConfinedX { group: 8 }),
        &f.root,
    )
    .unwrap();
    assert!(
        target
            .resolve(
                other
                    .application("registered:browser", &command)
                    .unwrap()
                    .unwrap(),
                &command
            )
            .is_err(),
        "recipe must not substitute another confined X group"
    );
    let mut policy = policy(NamespaceRecipeProfile::ConfinedX { group: 7 });
    policy
        .recipes
        .get_mut("app")
        .unwrap()
        .request
        .push(RecipePortalCapability::Clipboard);
    let set = ApplicationRecipeSet::load(&policy, &f.root).unwrap();
    assert!(
        target
            .resolve(
                set.application("registered:browser", &command)
                    .unwrap()
                    .unwrap(),
                &command
            )
            .is_err(),
        "recipe participation cannot exceed the admitted namespace"
    );
    policy.recipes.get_mut("app").unwrap().request.clear();
    let set = ApplicationRecipeSet::load(&policy, &f.root).unwrap();
    target.portal.1 = Arc::new(PortalObjectRecipient::new(NamespaceId::from_raw(99)));
    assert!(
        target
            .resolve(
                set.application("registered:browser", &command)
                    .unwrap()
                    .unwrap(),
                &command
            )
            .is_err()
    );
}

#[test]
fn preparation_refuses_a_replaced_conventional_x_listener() {
    let mut f = Fixture::with_profile(NamespaceProfile::Confined);
    let (target, old_listener) = target(&f, Some(7));
    let set = ApplicationRecipeSet::load(
        &policy(NamespaceRecipeProfile::ConfinedX { group: 7 }),
        &f.root,
    )
    .unwrap();
    let command = command();
    let resolved = target
        .resolve(
            set.application("registered:browser", &command)
                .unwrap()
                .unwrap(),
            &command,
        )
        .unwrap();
    let socket = f.root.join("group/X77");
    std::fs::remove_file(&socket).unwrap();
    let _replacement = UnixListener::bind(&socket).unwrap();
    drop(old_listener);
    let mut app = resolved
        .start(
            &f.service,
            &mut f.auth.coordinator,
            f.wake.notifier(),
            Instant::now(),
            crate::diagnostics::application::LaunchContext {
                source: crate::diagnostics::application::LaunchSource::Catalog,
                transaction: Some(32),
            },
        )
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        assert!(Instant::now() < deadline, "replaced group refusal deadline");
        f.auth.tick();
        match app.poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now()) {
            Some(ApplicationProcessEvent::Failed(_)) => break,
            None => {}
            _ => panic!("changed X listener must never start the application"),
        }
    }
    assert!(app.launch_identity().is_none());
    f.reclaimed();
}

#[test]
fn observer_resolution_has_no_x_or_host_admin_reach() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let (mut target, _listener) = target(&f, Some(7));
    target.x11 = None;
    let mut service = sophia_runtime::inspection::InspectionService::private().unwrap();
    service.fence(1, None).unwrap();
    let mut inspection = endpoint(5, "inspection", EndpointProtocol::NineP2000L);
    inspection.service.generation = service.generation().unwrap();
    target.inspection = Some((
        inspection.clone(),
        service
            .authenticated_acceptor(inspection.service.generation)
            .unwrap(),
    ));
    let set =
        ApplicationRecipeSet::load(&policy(NamespaceRecipeProfile::Observer), &f.root).unwrap();
    let resolved = target
        .resolve(
            set.application("registered:browser", &command())
                .unwrap()
                .unwrap(),
            &command(),
        )
        .unwrap();
    assert_eq!(
        resolved
            .request
            .approved
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["inspection", "portal"]
    );
    assert!(resolved.request.launch.environment.is_empty());
    assert!(resolved.request.launch.protection_domain.is_some());
    target.context.capabilities =
        NamespaceCapabilities::NONE.with_request(NamespacePortalCapability::Clipboard);
    assert!(
        target
            .resolve(
                set.application("registered:browser", &command())
                    .unwrap()
                    .unwrap(),
                &command()
            )
            .is_err(),
        "observer cannot inherit clipboard participation"
    );
}

#[test]
fn only_a_recipe_that_grants_host_services_resolves_to_them() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let (mut target, _listener) = target(&f, Some(7));
    let mut policy = policy(NamespaceRecipeProfile::ConfinedX { group: 7 });
    let load = |policy: &NamespacePolicyConfig| {
        let set = ApplicationRecipeSet::load(policy, &f.root).unwrap();
        let recipe = set.application("registered:browser", &command());
        recipe.unwrap().unwrap()
    };
    let (denied, granted) = {
        let denied = load(&policy);
        let recipe = policy.recipes.get_mut("app").unwrap();
        recipe.services = vec![sophia_config::ServiceName::System];
        (denied, load(&policy))
    };
    assert!(
        target.resolve(granted.clone(), &command()).is_err(),
        "without a service owner"
    );
    target.services = Some((
        endpoint(10, "service-reader", EndpointProtocol::NineP2000L),
        sophia_runtime::service_files::ServiceGrant {
            host: sophia_runtime::service_files::HostServices::new(false),
            services: vec![sophia_protocol::service_files::ServiceId::System],
            actions: vec![],
        },
    ));
    for (recipe, reads) in [(denied, false), (granted, true)] {
        let resolved = target.resolve(recipe, &command()).unwrap();
        assert_eq!(resolved.request.approved.contains_key("services"), reads);
        assert_eq!(resolved.services.host.is_some(), reads);
    }
}

#[test]
fn native_resolution_has_its_windows_and_no_x_or_inspection() {
    let f = Fixture::with_profile(NamespaceProfile::Confined);
    let (mut target, _listener) = target(&f, Some(7));
    let set = ApplicationRecipeSet::load(&policy(NamespaceRecipeProfile::Native), &f.root).unwrap();
    let recipe = set.application("registered:browser", &command());
    let recipe = recipe.unwrap().unwrap();
    let resolve = |target: &RecipeLaunchTarget| target.resolve(recipe.clone(), &command());
    let display = target.x11.take();
    assert!(resolve(&target).is_err(), "without a window owner");
    let (links, _linked) = std::sync::mpsc::channel();
    let mut windows = endpoint(8, "application", EndpointProtocol::NineP2000L);
    windows.service.generation = 1;
    target.application = Some((
        windows,
        ApplicationWindows {
            recipe: "demo".into(),
            images: sophia_9p_authority::windows::ImagePath::Unproved,
            links,
            keymap: Arc::from(&b"map"[..]),
            #[cfg(target_os = "linux")]
            host: None,
        },
    ));
    let resolved = resolve(&target).unwrap();
    let names: Vec<_> = resolved.request.approved.keys().collect();
    assert_eq!(names, ["application", "portal"]);
    assert!(resolved.services.application.is_some());
    assert!(resolved.services.inspection.is_none());
    assert!(resolved.request.launch.environment.is_empty());
    assert!(resolved.request.launch.protection_domain.is_some());
    #[cfg(target_os = "linux")]
    only_a_reviewed_program_gets_images(&mut target, &recipe);
    target.x11 = display;
    assert!(resolve(&target).is_err(), "with an X display");
    // Nor does a recipe for X take the windows of a native one.
    let set = policy(NamespaceRecipeProfile::ConfinedX { group: 7 });
    let set = ApplicationRecipeSet::load(&set, &f.root).unwrap();
    let recipe = set.application("registered:browser", &command());
    assert!(
        target
            .resolve(recipe.unwrap().unwrap(), &command())
            .is_err()
    );
}

#[cfg(target_os = "linux")]
fn only_a_reviewed_program_gets_images(
    target: &mut RecipeLaunchTarget,
    recipe: &Arc<LoadedNamespaceRecipe>,
) {
    use crate::namespace_launch::{image_budget, image_service, reviewed_programs};
    use sha2::{Digest, Sha256};
    use sophia_protocol::pixel_ring::RingRefusedReason;
    // A program of the host, which only root can change. The full check runs
    // in a user namespace, which shows root under another number.
    let root = std::os::unix::fs::MetadataExt::uid(&Path::new("/").metadata().unwrap());
    let reviewed = Path::new("/usr/bin/env").canonicalize().unwrap();
    let digest = Sha256::digest(std::fs::read(&reviewed).unwrap()).into();
    let list = [digest];
    let engine = sophia_runtime::EngineInstance::next().unwrap();
    let session = |list| {
        let programs = reviewed_programs::ReviewedPrograms::owned_by([root; 2], list);
        image_service::ImageHost::for_session(engine, programs)
    };
    assert!(session(&[]).is_none(), "nothing is reviewed");
    let whole = session(&list).unwrap();
    assert_eq!(whole.grant.guarantees(), Some(0), "nothing is proved");
    let (name, next) = ((whole.surface)(), (whole.surface)());
    assert!(name != next && name.is_valid());
    let other = whole.for_entry();
    target.application.as_mut().unwrap().1.host = Some(whole.for_entry());
    let host = |executable: &Path| {
        let command = ApplicationLaunchCommand {
            executable: executable.into(),
            ..command()
        };
        let resolved = target.resolve(recipe.clone(), &command).unwrap();
        resolved.services.application.unwrap().1.host
    };
    assert!(host(Path::new("/usr/bin/sleep")).is_none(), "not reviewed");
    // Two that run at once share the account, and it is whole again after them,
    // because nothing was sent.
    let ring = image_budget::LAUNCH_ACCOUNT_BYTES / 4;
    {
        let (one, two) = (host(&reviewed).unwrap(), host(&reviewed).unwrap());
        let _one = one.account.reserve_source(3 * ring).unwrap();
        let refused = two.account.reserve_source(2 * ring);
        assert!(matches!(refused, Err(RingRefusedReason::LimitReached)));
        let _two = two.account.reserve_source(ring).unwrap();
        assert!(one.account.reserve(1).is_err());
    }
    // A program that is started again pays from the same account. What it was
    // sent counts after its exit, so in the end no start gets any more.
    for _ in 0..4 {
        let started = host(&reviewed).unwrap();
        started.account.reserve_source(ring).unwrap().sent();
    }
    let refused = host(&reviewed).unwrap().account.reserve_source(ring);
    assert!(matches!(refused, Err(RingRefusedReason::LimitPermanent)));
    // Another entry has its own, and both together are the total.
    let rest = image_budget::ALL_APPLICATIONS_BYTES - 4 * ring;
    let _other = other.account.reserve(rest).unwrap();
    assert!(whole.account.reserve(1).is_err());
    target.application.as_mut().unwrap().1.host = None;
}
