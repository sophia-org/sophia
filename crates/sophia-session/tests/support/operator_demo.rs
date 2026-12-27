//! The demo permission is the only one for a window on a personal desktop, and
//! it covers one signed sequence and nothing beside it.
use super::*;
use crate::live_session::window_images::tests::opened;
use crate::operator::{DemoSteps, DesktopAccess, MAX_DEMO_LEASE, RecipeName};
use sophia_9p_authority::driver::{DriverService, Target, Transition, Window};
use sophia_factotum::operator::Purpose;
use sophia_protocol::{
    ClientAdmissionContext, ClientAdmissionId, ClientAuthProvenance, ClientAuthenticationMethod,
    DeviceId, InputEventKind, NamespaceCapabilities, NamespaceContext, NamespaceId,
    NamespaceProfile, SeatId, SurfaceId,
};

const APPLICATION: ClientAdmissionId = ClientAdmissionId::from_raw(6);

fn steps() -> DemoSteps {
    DemoSteps {
        recipe: RecipeName::new("demo").unwrap(),
        application: APPLICATION,
        size: (540, 352),
        click: (410, 260),
    }
}

fn window() -> WindowInput {
    WindowInput {
        application_session: NonZeroU64::MIN,
        seat: SeatId::from_raw(1),
        window: Window::parse(b"0000000000000001").unwrap(),
        namespace: NamespaceId::from_raw(4),
        driver: ClientAdmissionId::from_raw(7),
        driver_namespace: NamespaceId::from_raw(2),
        demo: Some(steps()),
    }
}

fn client(id: ClientAdmissionId, namespace: u64) -> ClientAdmissionContext {
    let namespace = NamespaceContext::new(
        NamespaceId::from_raw(namespace),
        NamespaceProfile::Confined,
        NamespaceCapabilities::NONE,
    );
    let method = ClientAuthenticationMethod::PeerCredentials;
    let provenance = ClientAuthProvenance::new(method, 1).unwrap();
    ClientAdmissionContext::new(id, namespace.unwrap(), provenance).unwrap()
}

fn policy(who: &Signer, catalog: &ControlCatalog) -> Policy {
    let mut policy = who.policy(catalog.clone());
    policy.commands.commands.clear();
    policy.profile = OperatorProfile::Isolated;
    policy.consent = AssistantConsent::AskEveryTime;
    policy.window_access = Some(WindowAccess::Demo);
    policy
}

fn admit() -> Statement {
    let (_f, _seat, _lock, catalog) = fixture();
    Statement {
        purpose: Purpose::Admit,
        seat: [1; 32],
        session: 1,
        attempt: 2,
        credential: 1,
        lock_epoch: 0,
        desktop: Desktop::Personal,
        policy: policy(&Signer::new(31), &catalog),
        channel: Channel::Launch {
            principal: 77,
            namespace: 2,
            launch: 1,
            audience: 2,
        },
        lease_ms: 60_000,
        window: Some(window()),
    }
}

fn refused(what: &str, change: impl FnOnce(&mut Statement)) {
    let mut statement = admit();
    assert!(statement.binding().is_ok());
    change(&mut statement);
    assert!(statement.binding().is_err(), "{what}");
}

#[test]
fn a_personal_desktop_admits_no_other_window_permission() {
    let mut statement = admit();
    assert!(statement.binding().is_ok());
    statement.window.as_mut().unwrap().demo = None;
    for access in [
        WindowAccess::Input,
        WindowAccess::ReadToggle,
        WindowAccess::ActivateToggle,
        WindowAccess::CopyFromWindow,
        WindowAccess::PasteToWindow,
    ] {
        statement.policy.window_access = Some(access);
        statement.desktop = Desktop::Disposable;
        assert!(statement.binding().is_ok(), "{access:?}");
        statement.desktop = Desktop::Personal;
        assert!(statement.binding().is_err(), "{access:?}");
    }
}

#[test]
fn the_demo_permission_brings_nothing_else() {
    refused("a person", |s| {
        s.policy.principal = Principal::HumanDevice(NonZeroU64::MIN);
    });
    refused("standing consent", |s| {
        s.policy.consent = AssistantConsent::AlwaysAllowWhileUnlocked;
    });
    refused("another profile", |s| {
        s.policy.profile = OperatorProfile::Assistant;
    });
    refused("inspection", |s| s.policy.inspection = NonZeroU64::new(1));
    refused("commands", |s| s.policy.commands = fixture().3);
    refused("the desktop", |s| {
        s.policy.desktop_access = Some(DesktopAccess::Input);
    });
    refused("a relay", |s| {
        s.channel = Channel::Ssh {
            host_key_sha256: [3; 32],
            session_id: vec![1; 32],
        };
    });
    #[cfg(feature = "remote-login")]
    refused("a remote desktop", |s| s.desktop = Desktop::RemoteOnly);
}

#[test]
fn a_target_outside_the_approval_is_refused() {
    let steps = |change: fn(&mut DemoSteps)| {
        move |s: &mut Statement| change(s.window.as_mut().unwrap().demo.as_mut().unwrap())
    };
    refused("no steps", |s| s.window.as_mut().unwrap().demo = None);
    refused("no window", |s| s.window = None);
    refused(
        "no application",
        steps(|d| d.application = ClientAdmissionId::from_raw(0)),
    );
    refused("left of it", steps(|d| d.click.0 = -1));
    refused("above it", steps(|d| d.click.1 = -1));
    refused("right of it", steps(|d| d.click.0 = d.size.0));
    refused("below it", steps(|d| d.click.1 = d.size.1));
    refused("a long lease", |s| {
        s.lease_ms = MAX_DEMO_LEASE.as_millis() as u64 + 1;
    });
    // The steps do not travel with another permission.
    refused("other input", |s| {
        s.desktop = Desktop::Disposable;
        s.policy.window_access = Some(WindowAccess::Input);
    });
}

#[test]
fn every_part_of_the_target_is_signed() {
    // One expiry for all: the clock would change the binding by itself.
    let approved = admit();
    let mut seen = std::collections::HashSet::from([approved.binding().unwrap()]);
    let changes: [fn(&mut WindowInput); 12] = [
        |w| w.demo.as_mut().unwrap().recipe = RecipeName::new("demo2").unwrap(),
        |w| w.application_session = NonZeroU64::new(2).unwrap(),
        |w| w.seat = SeatId::from_raw(2),
        |w| w.window = Window::parse(b"0000000000000002").unwrap(),
        |w| w.namespace = NamespaceId::from_raw(5),
        |w| w.driver = ClientAdmissionId::from_raw(8),
        |w| w.demo.as_mut().unwrap().application = ClientAdmissionId::from_raw(9),
        |w| w.demo.as_mut().unwrap().size.0 += 1,
        |w| w.demo.as_mut().unwrap().size.1 += 1,
        |w| w.demo.as_mut().unwrap().click.0 += 1,
        |w| w.demo.as_mut().unwrap().click.1 += 1,
        // The same numbers, the other way round.
        |w| w.demo.as_mut().unwrap().click = (260, 410 - 100),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut statement = approved.clone();
        change(statement.window.as_mut().unwrap());
        assert!(seen.insert(statement.binding().unwrap()), "change {i}");
    }
    let mut enroll = approved;
    enroll.purpose = Purpose::Enroll;
    enroll.window = None;
    enroll.lease_ms = 0;
    assert!(seen.insert(enroll.binding().unwrap()));
}

#[test]
fn the_steps_are_space_backspace_and_one_click() {
    let kinds = steps().records().map(|record| {
        let step = Transition::decode(&record).expect("a driver record");
        (step.kind, (step.x, step.y))
    });
    let key = |keycode, pressed| (InputEventKind::Key { keycode, pressed }, (0, 0));
    let button = |pressed| {
        let button = 272;
        (
            InputEventKind::PointerButton { button, pressed },
            (410, 260),
        )
    };
    assert_eq!(
        kinds,
        [
            key(57, true),
            key(57, false),
            key(14, true),
            key(14, false),
            button(true),
            button(false),
        ]
    );
}

#[test]
fn a_launched_agent_gets_these_steps_on_a_personal_desktop() {
    use sophia_runtime::{ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec};
    let (mut f, mut seat, lock, mut catalog) = fixture();
    catalog.commands.clear();
    let who = Signer::new(31);
    let sleeper = ProcessLaunchSpec::new("/usr/bin/sleep")
        .arg("20")
        .protection_domain(
            ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::NamespaceClient]).unwrap(),
        );
    let (_launch, mut child, worker) =
        protected_process(&mut f.coordinator, fixture_policy(77), sleeper).unwrap();
    let device = DeviceId::from_raw(99);
    let mut service =
        DriverService::new(window().seat, device, 1, 2, Duration::from_secs(2)).unwrap();
    service.set_active(true);
    service.allow(window().namespace, true).unwrap();
    let other = ClientAdmissionId::from_raw(8);
    let x = ClientAdmissionId::from_raw(10);
    let [demo, second, client_of_x] =
        [(APPLICATION, 101), (other, 102), (x, 103)].map(|(id, surface)| Target {
            application: client(id, 4),
            surface: SurfaceId::new(surface, 1),
        });
    let (windows, _kept) = opened(&[
        ("demo", demo.application, demo.surface),
        ("other", second.application, second.surface),
    ]);
    assert_eq!(windows.recipe(demo), Some("demo"));
    assert_eq!(windows.recipe(second), Some("other"));
    assert_eq!(windows.recipe(client_of_x), None);
    // The same numbers from an earlier Session are neither launched here nor
    // taken as a target.
    let mut earlier = demo;
    earlier.application.auth_provenance.session_generation += 1;
    assert_eq!(windows.recipe(earlier), None);
    assert!(service.register(earlier).is_err());

    let bound = [demo, second, client_of_x].map(|target| service.register(target).unwrap());
    let drive = |lease_ms, window, demo| Request::Drive {
        principal: who.principal(),
        lease_ms,
        window: WindowInput {
            demo,
            window,
            ..self::window()
        },
    };
    let enroll = || Request::Enroll(policy(&who, &catalog));
    let named = |application| DemoSteps {
        application,
        ..steps()
    };
    let driver = window().driver;
    // The approved application, the window, the driver, and whether it opens.
    let cases = [
        ("another application", named(other), bound[0], driver, false),
        ("another recipe", named(other), bound[1], driver, false),
        ("an X client", named(x), bound[2], driver, false),
        ("another driver", steps(), bound[0], other, false),
        ("the approved one", steps(), bound[0], driver, true),
    ];
    assert!(seat.begin(enroll(), who.peer(), &lock, &catalog).is_err());
    let mut requests = vec![
        (enroll(), None),
        (drive(60_000, bound[0], Some(steps())), None),
    ];
    for case in cases {
        requests.push((drive(60_000, case.2, Some(case.1)), Some(case)));
    }
    let mut opened = 0;
    for (request, case) in requests {
        if matches!(request, Request::Drive { .. }) {
            for (lease_ms, demo) in [(60_001, Some(steps())), (60_000, None)] {
                let peer = seat.protected_peer(worker.clone()).unwrap();
                let wrong = drive(lease_ms, bound[0], demo);
                assert!(seat.begin(wrong, peer, &lock, &catalog).is_err());
            }
        }
        let peer = seat.protected_peer(worker.clone()).unwrap();
        seat.begin(request, peer, &lock, &catalog).unwrap();
        let ch = challenge(&mut seat, &lock, &catalog);
        seat.submit_proof(ch.statement.attempt, &who.sign(&ch))
            .unwrap();
        let Progress::Verified(s) = progress(&mut seat, &lock, &catalog).unwrap() else {
            panic!("missing verdict")
        };
        let decision = match s.purpose {
            Purpose::Enroll => Decision::ConfirmEnrollment,
            Purpose::Admit => Decision::ApproveOnce,
        };
        seat.pending_notice().unwrap();
        let Some(shown) = seat.settle(&s, decision, &lock, &catalog).unwrap() else {
            continue;
        };
        seat.pending_notice().unwrap();
        let streams = seat.presented(&shown, None, &lock, &catalog).unwrap();
        assert!(streams.commands.is_none() && streams.inspection.is_none());
        assert!(streams.desktop.is_none());
        let grant = streams.input.unwrap();
        if let Some((what, _, _, driver, opens)) = case {
            let grant = grant.open_demo(&mut service, &windows, client(driver, 2));
            assert_eq!(grant.is_ok(), opens, "{what}");
            opened += usize::from(opens);
        } else {
            // The driver of ordinary window input takes any key.
            assert!(grant.open(&mut service, client(driver, 2)).is_err());
        }
        // One permission at a time, so each is tried before the next.
        assert!(seat.stop_current());
    }
    assert_eq!(opened, 1);
    child.request_termination().unwrap();
    while child.poll().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_recipe_has_the_name_that_a_configuration_may_give_it() {
    let longest = "r".repeat(64);
    for name in ["demo", "a-b_1", &longest] {
        assert_eq!(RecipeName::new(name).unwrap().as_str(), name);
    }
    for name in ["", "Demo", "de mo", "demo\0", &"r".repeat(65)] {
        assert!(RecipeName::new(name).is_none(), "{name:?}");
    }
}
