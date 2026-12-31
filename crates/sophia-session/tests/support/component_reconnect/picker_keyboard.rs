//! Type into a real application route while the picker has no focus lease.
use super::*;
use crate::live_session::tests::launcher_input_routing::opening_keys::{Desktop, key};
use sophia_engine::{LauncherInput, NativeLauncherCommand};

#[test]
fn a_bar_without_a_picker_never_takes_the_keyboard() {
    let mut h = Harness::inventory(1, None);
    let mut d = Desktop::new();
    let down = key(1, 30, true);
    let up = key(1, 30, false);
    d.route(vec![down.clone()], &[down.kind]);
    let accepted = h.catalog.request_open(&h.owner, output().id);
    d.sync(&mut h.owner, &h.catalog);
    d.pulse(Some(1));
    d.route(vec![up.clone()], &[up.kind]);
    let fresh = key(1, 31, true);
    let release = key(1, 31, false);
    d.route(
        vec![fresh.clone(), release.clone()],
        &[fresh.kind, release.kind],
    );
    assert!(!accepted && !h.catalog.opening_pending());
}

#[test]
fn an_accepted_opening_withholds_the_first_letter() {
    let mut h = picker();
    let mut d = Desktop::new();
    let a = key(1, 30, true);
    let up = key(1, 30, false);
    d.route(vec![a.clone()], &[a.kind]);
    assert!(h.catalog.request_open(&h.owner, output().id));
    d.sync(&mut h.owner, &h.catalog);
    d.pulse(None);
    // A client already owed a release keeps it. A new sequence is silent.
    d.route(vec![a.clone(), up.clone()], &[up.kind]);
    d.silent(vec![a.clone(), up]);
    d.pulse(None);
}

/// Reach actual Presented without granting a focus lease. The first deadline
/// survives settlement even though that ends the catalog's open request.
fn presented(
    h: &mut Harness,
    slot: ComponentConnectionKey,
    peer: &mut ShellConnection,
    d: &mut Desktop,
) {
    let id = open(h, slot, peer);
    let _image = draw(h, slot, peer, id);
    coordination::submit_launcher(h, &[output()], slot, peer, 1);
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.active());
    d.silent(vec![key(1, 1, true), key(1, 1, false), key(1, 31, true)]);
    h.backend.simulate_completion(output().id);
    h.owner
        .with_service(slot, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("launcher")
            };
            assert!(
                content
                    .observe_presentation(t, h.backend.runtime())
                    .unwrap()
            );
            assert!(t.native_launcher_focus().is_none());
        })
        .unwrap();
    h.catalog
        .settle_open_request(h.backend.runtime(), ComponentPresentation::Active);
    assert!(!h.catalog.opening_pending());
}

#[test]
fn a_visible_picker_without_focus_still_withholds_keys() {
    let mut h = picker();
    let (slot, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    let mut d = Desktop::new();
    presented(&mut h, slot, &mut peer, &mut d);
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.active());
    d.silent(vec![key(1, 30, true), key(1, 30, false), key(1, 31, true)]);
    h.catalog.age_focus_wait(Duration::from_secs(4));
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(d.capture.native_active());
    d.silent(vec![key(1, 31, true), key(1, 31, false)]);
    d.pulse(None);
    h.catalog.age_focus_wait(Duration::from_secs(20));
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    let fresh = d.route(
        vec![key(1, 30, true), key(1, 30, false), key(1, 1, true)],
        &[],
    );
    assert_eq!(fresh.launcher_events.len(), 2);
    assert!(matches!(
        &fresh.launcher_events[0].input,
        LauncherInput::Native {
            command: NativeLauncherCommand::Input { kind: NativeLauncherInputKind::Text, text },
            ..
        } if text == "a"
    ));
    let dismiss = &fresh.launcher_events[1];
    assert!(matches!(
        dismiss.input,
        LauncherInput::Native {
            command: NativeLauncherCommand::Dismiss,
            ..
        }
    ));
    assert!(
        component_service::dispatch_native_input(&mut h.owner, &mut h.catalog, dismiss).unwrap()
    );
    d.sync(&mut h.owner, &h.catalog);
    let letter = key(1, 30, true);
    d.route(vec![key(1, 1, false), letter.clone()], &[letter.kind]);
}

#[test]
fn no_focus_credit_cannot_extend_the_opening_deadline() {
    let mut h = picker();
    let (slot, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    let mut d = Desktop::new();
    presented(&mut h, slot, &mut peer, &mut d);
    deferral::fill(&mut h, slot);
    h.catalog.age_focus_wait(Duration::from_secs(4));
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.active());
    assert!(d.capture.blocks_application_keys());
    let a = key(1, 30, true);
    d.silent(vec![a.clone()]);
    h.catalog.age_focus_wait(Duration::from_secs(1));
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.blocks_application_keys());
    d.silent(vec![a.clone(), key(1, 30, false)]);
    d.route(vec![a.clone()], &[a.kind]);
}

#[test]
fn a_replacement_gets_only_the_time_left_since_acceptance() {
    let mut h = picker();
    let mut d = Desktop::new();
    let (first, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    open(&mut h, first, &mut peer);
    h.catalog.age_open_request(Duration::from_secs(4));
    drop(peer);
    h.service_until_revoked(first);
    turn(&mut h, ComponentPresentation::Active);
    h.catalog.age_open_request(Duration::from_secs(3));
    d.sync(&mut h.owner, &h.catalog);
    d.silent(vec![key(1, 32, true)]);
    let limit = h.catalog.accepted_at() + Duration::from_secs(10);
    let (second, mut peer) = wire::connect(&mut h.owner, 1);
    presented(&mut h, second, &mut peer, &mut d);
    assert_eq!(opening(&mut h, second), Some(2));
    h.owner
        .with_service(second, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("launcher")
            };
            let expected = t.native_launcher_state().unwrap().0;
            assert!(
                !h.catalog
                    .check_focus_wait_at(content, t, limit - Duration::from_nanos(1))
            );
            assert!(h.catalog.check_focus_wait_at(content, t, limit));
            assert_eq!(t.native_launcher_closed_opening(), Some(expected));
            assert!(t.native_launcher_focus().is_none());
            assert!(
                !content
                    .service_focus(t, TransactionId::from_raw(181))
                    .unwrap()
            );
            assert!(!h.catalog.check_focus_wait_at(content, t, limit));
        })
        .unwrap();
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.blocks_application_keys());
    d.silent(vec![key(1, 32, false), key(1, 31, false)]);
    let a = key(1, 30, true);
    d.route(vec![a.clone()], &[a.kind]);
}

#[test]
fn failed_and_expired_opens_swallow_only_their_own_key_sequences() {
    for end in ["unsent", "unseen", "failed", "covered"] {
        let mut h = picker();
        let mut d = Desktop::new();
        let (slot, mut peer) = wire::connect(&mut h.owner, 1);
        assert!(h.catalog.queue_open(if end == "failed" {
            OutputId::from_raw(9)
        } else {
            output().id
        }));
        d.sync(&mut h.owner, &h.catalog);
        let a = key(1, 30, true);
        let b = key(2, 30, true);
        d.silent(vec![a.clone()]);
        if end == "unseen" {
            open(&mut h, slot, &mut peer);
        }
        if matches!(end, "unseen" | "unsent") {
            h.catalog.age_open_request(Duration::from_secs(5));
        }
        turn(
            &mut h,
            if end == "covered" {
                ComponentPresentation::Covered
            } else {
                ComponentPresentation::Active
            },
        );
        d.sync(&mut h.owner, &h.catalog);
        assert!(!d.capture.blocks_application_keys(), "{end}");
        d.route(vec![b.clone()], &[b.kind]);
        d.silent(vec![a.clone(), key(1, 30, false)]);
        d.pulse(Some(2));
        d.route(vec![a.clone()], &[a.kind]);
    }
}

/// The previous focus remains usable while a repaint is only prepared.
/// A new Presented invalidates it, even if the next Focus cannot be sent.
#[test]
fn a_repaint_cannot_keep_the_keyboard_without_renewing_focus() {
    repaint(Repaint::QueueFull);
    repaint(Repaint::Stale);
}

#[test]
fn a_matching_picture_can_restore_focus_before_the_deadline() {
    repaint(Repaint::Recover);
}

enum Repaint {
    QueueFull,
    Stale,
    Recover,
}

fn repaint(case: Repaint) {
    let mut h = picker();
    let mut d = Desktop::new();
    let (slot, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    presented(&mut h, slot, &mut peer, &mut d);
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(d.capture.native_active());
    h.owner
        .with_service(slot, |_, t| {
            wire::outcome(t, &mut peer, 1, 2);
            assert_eq!(t.native_launcher_focus().unwrap().candidate_generation, 1);
        })
        .unwrap();
    coordination::submit_launcher(&mut h, &[output()], slot, &mut peer, 2);
    // With credit to spare, a text edit can still make the frame
    // obsolete between submission and display. Acknowledge the edit so
    // there is no outstanding input deadline to rescue the opening.
    if !matches!(case, Repaint::QueueFull) {
        h.owner
            .with_service(slot, |_, t| {
                let binding = t.native_launcher_focus().unwrap();
                let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
                let micros = now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1000;
                let event = t
                    .issue_native_launcher_input(
                        binding,
                        TransactionId::from_raw(113),
                        NativeLauncherInputKind::Text,
                        "a",
                        micros,
                    )
                    .unwrap()
                    .unwrap();
                let ticket = peer
                    .enqueue_native_input_response(
                        TransactionId::from_raw(114),
                        sophia_protocol::NativeLauncherInputAck {
                            event,
                            disposition: 1,
                        },
                        None,
                    )
                    .unwrap();
                wire::flush(t, &mut peer, ticket);
                assert!(t.poll_native_launcher_input_ack().unwrap().unwrap().2);
            })
            .unwrap();
    }
    h.backend.simulate_completion(output().id);
    h.owner
        .with_service(slot, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("launcher")
            };
            assert!(t.native_launcher_focus().is_some());
            assert!(
                content
                    .observe_presentation(t, h.backend.runtime())
                    .unwrap()
            );
            assert!(t.native_launcher_focus().is_none());
        })
        .unwrap();
    if matches!(case, Repaint::QueueFull) {
        deferral::fill(&mut h, slot);
    }
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(!d.capture.active());
    assert!(d.capture.blocks_application_keys());
    let letter = key(1, 30, true);
    d.silent(vec![letter.clone()]);
    let limit = h.catalog.focus_deadline().expect("renewal deadline");
    turn(&mut h, ComponentPresentation::Active);
    assert_eq!(h.catalog.focus_deadline(), Some(limit));
    if matches!(case, Repaint::Recover) {
        h.owner
            .with_service(slot, |_, t| wire::outcome(t, &mut peer, 2, 2))
            .unwrap();
        coordination::submit_launcher(&mut h, &[output()], slot, &mut peer, 3);
        h.backend.simulate_completion(output().id);
        h.owner
            .with_service(slot, |service, t| {
                let ShellComponentService::Launcher { content, .. } = service else {
                    panic!("launcher")
                };
                assert!(
                    content
                        .observe_presentation(t, h.backend.runtime())
                        .unwrap()
                );
                assert!(!h.catalog.check_focus_wait_at(
                    content,
                    t,
                    limit - Duration::from_nanos(1)
                ));
            })
            .unwrap();
        assert_eq!(h.catalog.focus_deadline(), Some(limit));
        turn(&mut h, ComponentPresentation::Active);
        d.sync(&mut h.owner, &h.catalog);
        assert_eq!(d.capture.native_binding().unwrap().candidate_generation, 3);
        assert!(h.catalog.focus_deadline().is_none());
        d.silent(vec![key(1, 30, false)]);
        return;
    }
    h.owner
        .with_service(slot, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("launcher")
            };
            assert!(
                !h.catalog
                    .check_focus_wait_at(content, t, limit - Duration::from_nanos(1))
            );
            assert!(h.catalog.check_focus_wait_at(content, t, limit));
            assert!(t.native_launcher_focus().is_none());
            assert!(!content.holds_opening(1));
        })
        .unwrap();
    d.sync(&mut h.owner, &h.catalog);
    assert!(
        !d.capture.blocks_application_keys(),
        "second picture still holds typing after five seconds without focus"
    );
    d.silent(vec![key(1, 30, false)]);
    d.route(vec![letter.clone()], &[letter.kind]);
}

#[test]
fn the_next_opening_has_its_own_focus_deadline() {
    let mut h = picker();
    let mut d = Desktop::new();
    let (slot, mut peer) = wire::connect(&mut h.owner, 1);
    assert!(h.catalog.queue_open(output().id));
    open(&mut h, slot, &mut peer);
    d.sync(&mut h.owner, &h.catalog);
    d.silent(vec![key(1, 30, true)]);
    h.catalog.age_open_request(Duration::from_secs(5));
    turn(&mut h, ComponentPresentation::Active);
    assert!(h.catalog.queue_open(output().id));
    presented(&mut h, slot, &mut peer, &mut d);
    assert_eq!(opening(&mut h, slot), Some(2));
    turn(&mut h, ComponentPresentation::Active);
    d.sync(&mut h.owner, &h.catalog);
    assert!(d.capture.native_active());
    assert!(h.catalog.focus_deadline().is_none());
    d.silent(vec![key(1, 30, false)]);
}
