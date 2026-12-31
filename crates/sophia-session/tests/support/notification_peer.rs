//! Separate protected launches. Only the fixture barriers and the three
//! edge target words leave a peer outside the authenticated role protocol.
use super::*;
use crate::live_session::metadata_shell::component_session::PortalEdge;
use sophia_portal::execution_fence::PortalExecutionFence;
use sophia_portal_client::notification::{
    Client, DISMISS, Error, Identity, Notice, Outcome, Publication, Role, Status,
};
use sophia_protocol::ContentActionAck;
use std::fs;

#[test]
fn protected_notification_rust_peers() {
    for case in [
        "activate",
        "dismiss",
        "foreign",
        "replaced",
        "late",
        "lock",
        "reconnect",
    ] {
        paired(None, case);
    }
}

#[test]
#[ignore = "requires SOPHIA_NOTIFICATION_PEER built from the pinned C SDK"]
fn protected_notification_cross_language() {
    for mode in ["sender", "presenter"] {
        paired(Some(mode), "activate");
    }
}

fn paired(external: Option<&str>, case: &str) {
    let mut f = Fixture::new();
    f.auth.coordinator.configure_issuers(2).unwrap();
    let bootstrap = external.map(|_| external_bootstrap());
    let from = if external == Some("sender") {
        "inspect"
    } else {
        "sender"
    };
    let to = if external == Some("presenter") {
        "inspect"
    } else {
        "presenter"
    };
    let (_source_owner, mut sender) = observer_named(&f, from);
    let (_target_owner, mut presenter) = observer_named(&f, to);
    let source = sender.recipes[from].1.context.id;
    let target = &mut presenter.recipes.get_mut(to).unwrap().1;
    target.principal += 1;
    let fence = PortalExecutionFence::default();
    let provider = Arc::new(
        issuer::PortalProvider::notifications(
            (from, source),
            (to, target.context.id),
            fence.clone(),
            31.try_into().unwrap(),
        )
        .unwrap(),
    );
    assert!(provider.prompts().is_none());
    let mut edge = PortalEdge::new(&provider);
    assert!(provider.current_edge().is_some());
    let mut running = Vec::new();
    let until = Instant::now() + Duration::from_secs(20);
    let display = f.root.join("display");
    let publisher = f.root.join("publisher");
    for (mode, dir, assignment) in [
        ("presenter", &display, &mut presenter),
        ("sender", &publisher, &mut sender),
    ] {
        fs::DirBuilder::new().mode(0o700).create(dir).unwrap();
        let mut domain =
            ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::NamespaceClient])
                .unwrap()
                .path(ProtectionPath::read_write(dir))
                .unwrap();
        let mut request = f.request();
        let launch = if external == Some(mode) {
            let peer = PathBuf::from(std::env::var_os("SOPHIA_NOTIFICATION_PEER").unwrap());
            assert!(peer.is_absolute() && peer.is_file());
            domain = domain.path(ProtectionPath::read_only(&peer)).unwrap();
            ProcessLaunchSpec::new(&bootstrap.as_ref().unwrap().0)
                .arg(&peer)
                .arg(mode)
                .arg("unused")
        } else {
            ProcessLaunchSpec::new(std::env::current_exe().unwrap())
                .arg("--ignored")
                .arg("--nocapture")
                .arg("notification_client_child")
                .env("SOPHIA_TEST_PARTICIPANT", mode)
                .env("SOPHIA_TEST_RESULT", case)
                .env("SOPHIA_TEST_SOURCE", source.raw().to_string())
        };
        request.launch = launch
            .env("SOPHIA_TEST_REPORTS", dir)
            .protection_domain(domain);
        let assignment = issuer::Assignment {
            provider: Some(provider.clone()),
            policy: assignment.policy.clone(),
            recipes: assignment.recipes.clone(),
        };
        let mut pending = f
            .service
            .start_with(
                request,
                &mut f.auth.coordinator,
                f.wake.notifier(),
                Instant::now(),
                Some(assignment),
            )
            .unwrap();
        loop {
            assert!(Instant::now() < until, "notification issuer start");
            f.auth.tick();
            if let Some(mut process) = pending
                .poll(&mut f.auth.coordinator, f.wake.notifier(), Instant::now())
                .unwrap()
            {
                // A new launch and an independent grant can contend for the
                // same nonblocking generation allocator. Finish setup in order.
                while mode == "presenter" && !display.join("ready").exists() {
                    assert!(Instant::now() < until, "presenter readiness for {case}");
                    f.auth.tick();
                    let supervisor = process.supervisor.as_mut().unwrap();
                    supervisor.poll().unwrap();
                    if let Some(status) = supervisor.take_exit_status() {
                        panic!("presenter exited before readiness for {case}: {status}");
                    }
                }
                running.push(process);
                break;
            }
        }
    }
    let mut issued = false;
    while !running.is_empty() {
        assert!(
            Instant::now() < until,
            "paired peers timed out, issued {issued}"
        );
        f.auth.tick();
        for (src, dst, name) in [
            (&display, &publisher, "ready"),
            (&publisher, &display, "published"),
        ] {
            if src.join(name).exists() && !dst.join(name).exists() {
                fs::write(dst.join(name), []).unwrap()
            }
        }
        if !issued && display.join("target").exists() {
            let bytes = fs::read(display.join("target")).unwrap();
            assert_eq!(bytes.len(), 24);
            let mut words = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|n| u64::from_le_bytes(*n));
            let target = (
                words.next().unwrap(),
                words.next().unwrap(),
                words.next().unwrap(),
            );
            assert_eq!(target.2, if case == "dismiss" { 5 } else { 2 });
            edge.display(2, target);
            let ack = edge.issue();
            assert_eq!(
                (ack.target_id, ack.target_generation, ack.action_id),
                target
            );
            match case {
                "foreign" => {
                    let mut wrong = ack.clone();
                    wrong.target_id += 1;
                    edge.acknowledge(wrong);
                    edge.acknowledge(ContentActionAck {
                        disposition: 2,
                        ..ack
                    });
                }
                "replaced" => {
                    // Same target words, different presented candidate.
                    edge.display(3, target);
                    edge.acknowledge(ack);
                }
                "late" => edge.acknowledge_after_expiry(ack),
                "lock" => {
                    fence.block();
                    fence.unblock();
                    edge.acknowledge(ack);
                }
                "reconnect" => {
                    let previous = provider.current_edge().unwrap();
                    edge.retire();
                    assert!(previous.upgrade().is_none());
                    edge = PortalEdge::new(&provider);
                    assert!(provider.current_edge().is_some());
                }
                _ => edge.acknowledge(ack),
            }
            if matches!(case, "lock" | "reconnect") {
                for dir in [&publisher, &display] {
                    fs::write(dir.join("revoked"), []).unwrap();
                }
            }
            if matches!(case, "foreign" | "replaced" | "late") {
                // A fresh dismissal must win over every invalid activation.
                let index = u64::from(DISMISS);
                let dismiss = (target.0 - target.2 + index, target.1, index);
                edge.display(if case == "replaced" { 4 } else { 3 }, dismiss);
                let ack = edge.issue();
                assert_eq!(
                    (ack.target_id, ack.target_generation, ack.action_id),
                    dismiss
                );
                edge.acknowledge(ack);
            }
            issued = true;
        }
        running.retain_mut(|child| {
            let supervisor = child.supervisor.as_mut().unwrap();
            supervisor.poll().unwrap();
            let Some(status) = supervisor.take_exit_status() else {
                return true;
            };
            assert!(status.success(), "{status}");
            false
        });
    }
    assert!(issued);
    edge.retire();
    f.reclaimed();
    eprintln!("protected notifications external={external:?} case={case} passed");
}

#[test]
#[ignore = "protected notification peer started by its own issuer"]
fn notification_client_child() {
    let until = Instant::now() + Duration::from_secs(15);
    let mode = std::env::var("SOPHIA_TEST_PARTICIPANT").unwrap();
    let case = std::env::var("SOPHIA_TEST_RESULT").unwrap();
    let expected_source: u64 = std::env::var("SOPHIA_TEST_SOURCE")
        .unwrap()
        .parse()
        .unwrap();
    let dir = PathBuf::from(std::env::var_os("SOPHIA_TEST_REPORTS").unwrap());
    let role = if mode == "sender" {
        Role::Sender
    } else {
        Role::Presenter
    };
    let (grant, _names, mut admitted) = admitted_recipe(until, &mode);
    for name in [
        b"policy-v1".as_slice(),
        b"handoff-v1",
        b"transfer",
        b"transport-ring-v1",
        if role == Role::Sender {
            b"notices-v1"
        } else {
            b"notify-v1"
        },
    ] {
        let (tag, _) = admitted.role.walk(admitted.root, &[name]).unwrap();
        assert!(matches!(admitted.role.wait(tag,until),Ok(Reply::Error(e)) if e.0==2));
    }
    let mut client = Client::start(
        admitted.role,
        admitted.root,
        role,
        grant,
        Instant::now(),
        until,
    )
    .unwrap();
    let publication = |generation| Publication {
        id: Identity {
            grant,
            number: 77,
            generation,
        },
        notice: Notice {
            urgency: 2,
            summary: if generation == 1 { "First" } else { "Ready" }.into(),
            body: if generation == 1 { "" } else { "untrusted" }.into(),
            actions: vec!["Later".into(), "Show".into()],
        },
    };
    let step = |c: &mut Client| loop {
        assert!(Instant::now() < until, "notification reply deadline");
        match c.poll(Instant::now()) {
            Ok(Status::Waiting) => std::thread::yield_now(),
            status => break status,
        }
    };
    let wait = |name: &str| {
        while !dir.join(name).exists() {
            assert!(Instant::now() < until, "notification barrier {name}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    assert_eq!(step(&mut client), Ok(Status::Ready));
    if role == Role::Sender {
        wait("ready");
        for generation in 1..=2 {
            client
                .publish(&publication(generation), Instant::now())
                .unwrap();
            assert_eq!(step(&mut client), Ok(Status::Published));
        }
        fs::write(dir.join("published"), []).unwrap();
    } else {
        fs::write(dir.join("ready"), []).unwrap();
        wait("published");
    }
    let mut ticket = None;
    loop {
        let revoked = matches!(case.as_str(), "lock" | "reconnect")
            && (role == Role::Sender || ticket.is_some());
        if revoked {
            wait("revoked");
        }
        client.request(Instant::now()).unwrap();
        let reply = step(&mut client);
        if revoked {
            assert!(
                matches!(reply, Err(Error::Remote(errno)) if errno.0 == 116),
                "{reply:?}"
            );
            assert!(client.display(Instant::now()).is_none());
            break;
        }
        match reply.unwrap() {
            Status::Idle if ticket.is_some() => break,
            Status::Idle => (),
            Status::Display if role == Role::Presenter => {
                let shown = client.display(Instant::now()).unwrap();
                assert_eq!(shown.source, expected_source);
                assert_eq!((shown.grant, shown.generation), (grant, 2));
                assert!(shown.notice == publication(2).notice);
                if let Some(first) = ticket {
                    assert_eq!(shown.ticket, first)
                } else {
                    let (t, g, a) = shown
                        .target(if case == "dismiss" { DISMISS } else { 2 })
                        .unwrap();
                    let bytes = [t, g, a].map(u64::to_le_bytes).concat();
                    fs::write(dir.join("tmp"), bytes).unwrap();
                    fs::rename(dir.join("tmp"), dir.join("target")).unwrap();
                    ticket = Some(shown.ticket);
                }
            }
            Status::Result(outcome) if role == Role::Sender => {
                assert_eq!(
                    outcome,
                    if case == "activate" {
                        Outcome::Activated(2)
                    } else {
                        Outcome::Dismissed
                    }
                );
                break;
            }
            status => panic!("unexpected notification status {status:?}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
