use super::*;

#[path = "native_launcher_deadlines.rs"]
mod deadlines;
#[path = "native_launcher_input_limits.rs"]
mod input_limits;

fn setup() -> (
    ContentEpochRegistry,
    Peer,
    Vec<ContentAllocationSnapshot>,
    ShellApplicationCatalog,
) {
    let mut r = empty();
    let mut peer = Peer::connected(&mut r);
    let allocations = peer.allocation(&mut r);
    peer.upload(&mut r);
    (r, peer, allocations, catalog())
}
fn present(
    r: &mut ContentEpochRegistry,
    p: &mut Peer,
    a: &[ContentAllocationSnapshot],
    c: &ShellApplicationCatalog,
    generation: u64,
    revision: u64,
    drain: bool,
) {
    p.transport
        .grant_content_permit(r, tx(3), OUTPUT, generation, generation, 0)
        .unwrap();
    p.transport.poll_io(r).unwrap();
    assert!(matches!(
        p.read_content(r).1,
        ShellContentRecord::FramePermit(_)
    ));
    let mut b = begin();
    b.content.candidate_generation = generation;
    b.content.pacing_permit = generation;
    b.state_revision = revision;
    let mut ch = chunk();
    ch.candidate_generation = generation;
    p.candidate_parts(r, b, ch);
    let current = NativeLauncherCandidateContext {
        state_revision: revision,
        ..native(c)
    };
    assert_eq!(
        p.transport
            .service_native_launcher_content(r, context(a), current, 0)
            .unwrap(),
        3
    );
    let _bundle = p
        .transport
        .begin_native_launcher_submission(r, generation, context(a), current, 0)
        .unwrap();
    p.transport
        .content_prepared(r, GRANT, OUTPUT, generation, 1, 1, 0)
        .unwrap();
    if generation == 1 {
        assert_eq!(
            p.transport.install_native_launcher_focus(r, tx(10)),
            Err(ShellTransportError::WrongCandidate)
        );
    }
    p.transport
        .content_presented(r, GRANT, OUTPUT, generation, generation + 10, 1, 1)
        .unwrap();
    if drain {
        p.transport.poll_io(r).unwrap();
        for kind in [1, 2] {
            assert!(
                matches!(p.read_content(r).1,ShellContentRecord::CandidateOutcome(v) if v.kind==kind && v.candidate_generation==generation)
            );
        }
    }
}
fn initial_focus(
    r: &mut ContentEpochRegistry,
    p: &mut Peer,
    a: &[ContentAllocationSnapshot],
    c: &ShellApplicationCatalog,
) -> NativeLauncherBinding {
    present(r, p, a, c, 1, 1, true);
    let f = p
        .transport
        .install_native_launcher_focus(r, tx(30))
        .unwrap();
    p.transport.poll_io(r).unwrap();
    assert_eq!(p.read_native(r).1, ShellNativeLauncherRecord::Focus(f));
    f
}
fn input(
    p: &mut Peer,
    r: &mut ContentEpochRegistry,
    kind: NativeLauncherInputKind,
    text: &str,
    issued: u64,
) -> NativeLauncherInput {
    let binding = p.transport.native_launcher_focus().unwrap();
    let expected = p
        .transport
        .issue_native_launcher_input(r, binding, tx(40), kind, text, issued)
        .unwrap()
        .unwrap();
    p.transport.poll_io(r).unwrap();
    let (_, ShellNativeLauncherRecord::Input(v)) = p.read_native(r) else {
        panic!()
    };
    assert_eq!(v.event, expected);
    v
}
fn ack(
    p: &mut Peer,
    r: &mut ContentEpochRegistry,
    event: NativeLauncherEvent,
    disposition: u16,
) -> bool {
    p.send(
        r,
        ShellNativeLauncherRecord::InputAck(NativeLauncherInputAck { event, disposition }),
    );
    p.transport
        .poll_native_launcher_input_ack(r)
        .unwrap()
        .unwrap()
        .2
}
fn no_frame(p: &mut Peer, r: &mut ContentEpochRegistry) {
    p.no_event(r);
}

#[test]
fn presented_outcome_precedes_focus_and_prepared_cannot_install_it() {
    let (mut r, mut p, a, c) = setup();
    assert_eq!(
        p.transport.install_native_launcher_focus(&mut r, tx(10)),
        Err(ShellTransportError::WrongCandidate)
    );
    present(&mut r, &mut p, &a, &c, 1, 1, false);
    let f = p
        .transport
        .install_native_launcher_focus(&mut r, tx(10))
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    for kind in [1, 2] {
        assert!(
            matches!(p.read_content(&mut r).1,ShellContentRecord::CandidateOutcome(v) if v.kind==kind)
        );
    }
    assert_eq!(p.read_native(&mut r).1, ShellNativeLauncherRecord::Focus(f));
    assert_eq!(f.grant, GRANT);
    assert_eq!(f.opening, 7);
    assert_eq!(f.candidate_generation, 1);
    assert_eq!(f.presentation_epoch, 11);
    assert_eq!(f.focus_lease, 1);
    assert_eq!(
        p.transport
            .install_native_launcher_focus(&mut r, tx(11))
            .unwrap(),
        f
    );
    no_frame(&mut p, &mut r);
}

#[test]
fn maximum_utf8_input_and_exact_ack_keep_original_binding() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let text = "é".repeat(128);
    let v = input(&mut p, &mut r, NativeLauncherInputKind::Text, &text, 10);
    assert_eq!(v.text, text);
    assert_eq!(v.event.binding, focus);
    assert_eq!(v.event.state_revision, 2);
    assert_eq!(v.issued_mono_usec, 10);
    let mut wrong = v.event;
    wrong.binding.focus_lease += 1;
    assert!(!ack(&mut p, &mut r, wrong, 1));
    assert!(ack(&mut p, &mut r, v.event, 1));
    assert!(!ack(&mut p, &mut r, v.event, 1));
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 2);
    assert!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                focus,
                tx(41),
                NativeLauncherInputKind::Text,
                &"é".repeat(129),
                11
            )
            .is_err()
    );
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 2);
}

#[test]
fn enter_waits_for_exact_revision_and_keeps_original_issuance_time() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let edit = input(&mut p, &mut r, NativeLauncherInputKind::Text, "app", 10);
    let before = p.transport.content_accounting(&r).response_records;
    assert_eq!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                focus,
                tx(41),
                NativeLauncherInputKind::Accept,
                "",
                11
            )
            .unwrap(),
        None
    );
    assert_eq!(
        p.transport.content_accounting(&r).response_records,
        before + 1
    );
    no_frame(&mut p, &mut r);
    present(&mut r, &mut p, &a, &c, 2, 2, true);
    assert!(p.transport.native_launcher_focus().is_none());
    assert!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                focus,
                tx(42),
                NativeLauncherInputKind::Text,
                "x",
                12
            )
            .is_err()
    );
    let current = p
        .transport
        .install_native_launcher_focus(&mut r, tx(43))
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    assert!(current.focus_lease > focus.focus_lease);
    assert!(
        matches!(p.read_native(&mut r).1,ShellNativeLauncherRecord::FocusRevoked(v) if v.binding==focus)
    );
    assert_eq!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::Focus(current)
    );
    let (transaction, ShellNativeLauncherRecord::Input(enter)) = p.read_native(&mut r) else {
        panic!()
    };
    assert_eq!(transaction, tx(41));
    assert_eq!(enter.kind, NativeLauncherInputKind::Accept);
    assert_eq!(enter.issued_mono_usec, 11);
    assert_eq!(enter.event.binding, current);
    assert_eq!(enter.event.state_revision, 2);
    assert!(ack(&mut p, &mut r, edit.event, 1));
    assert!(ack(&mut p, &mut r, enter.event, 2));
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 2);
    no_frame(&mut p, &mut r);
}

#[test]
fn revocation_releases_deferred_enter_credit_before_the_repaint() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let edit = input(&mut p, &mut r, NativeLauncherInputKind::Text, "app", 10);
    let before = p.transport.content_accounting(&r).response_records;
    let mut t = p.transport.connection(&mut r);
    assert_eq!(
        t.issue_native_launcher_input(focus, tx(41), NativeLauncherInputKind::Accept, "", 11)
            .unwrap(),
        None
    );
    t.revoke_native_launcher_accepts();
    assert_eq!(p.transport.content_accounting(&r).response_records, before);
    present(&mut r, &mut p, &a, &c, 2, 2, true);
    p.transport
        .install_native_launcher_focus(&mut r, tx(43))
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::Focus(_)
    ));
    no_frame(&mut p, &mut r);
    assert!(ack(&mut p, &mut r, edit.event, 1));
}

#[test]
fn a_later_edit_invalidates_unsent_enter_instead_of_retargeting_it() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    input(&mut p, &mut r, NativeLauncherInputKind::Text, "a", 10);
    assert_eq!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                focus,
                tx(41),
                NativeLauncherInputKind::Accept,
                "",
                11
            )
            .unwrap(),
        None
    );
    input(&mut p, &mut r, NativeLauncherInputKind::Next, "", 12);
    present(&mut r, &mut p, &a, &c, 2, 3, true);
    p.transport
        .install_native_launcher_focus(&mut r, tx(43))
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    assert!(
        matches!(p.read_native(&mut r).1,ShellNativeLauncherRecord::Focus(v) if v.state_revision==3)
    );
    no_frame(&mut p, &mut r);
}

#[test]
fn bounded_receipts_refuse_new_input_without_advancing_revision() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let mut first = None;
    for issued in 1..=16 {
        let v = input(&mut p, &mut r, NativeLauncherInputKind::Text, "x", issued);
        first.get_or_insert(v.event);
    }
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 17);
    assert_eq!(
        p.transport.issue_native_launcher_input(
            &mut r,
            focus,
            tx(41),
            NativeLauncherInputKind::Text,
            "x",
            17
        ),
        Err(ShellTransportError::ContentQueueSaturated)
    );
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 17);
    assert!(ack(&mut p, &mut r, first.unwrap(), 1));
    let v = input(&mut p, &mut r, NativeLauncherInputKind::Text, "x", 17);
    assert_eq!(v.event.state_revision, 18);
}

#[test]
fn closing_uses_owned_credits_and_disarms_before_more_input() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let filler = ShellContentRecord::ResourceStatus(ContentResourceStatus {
        grant: GRANT,
        resource: ContentResourceId {
            id: 99,
            generation: 1,
        },
        status: 3,
        reason: ContentReason::Stale as u16,
        next_ordinal: 0,
        admitted_bytes: 0,
    });
    let mut sent = 0;
    let mut saturated = false;
    for _ in 0..4096 {
        match p.transport.send_content_record(&mut r, tx(50), &filler) {
            Ok(()) => {
                sent += 1;
                // Fill both the event journal and the pending output queue.
                p.transport.poll_io(&mut r).unwrap();
            }
            Err(ShellTransportError::ContentQueueSaturated) => {
                saturated = true;
                break;
            }
            Err(error) => panic!("unexpected send failure: {error}"),
        }
    }
    assert!(saturated);
    let count = p.transport.content_accounting(&r).response_records;
    p.transport
        .close_native_launcher(&mut r, opening(), tx(51), ContentReason::Cancelled)
        .unwrap();
    assert!(p.transport.native_launcher_state().is_none());
    assert!(p.transport.native_launcher_focus().is_none());
    assert_eq!(p.transport.content_accounting(&r).response_records, count);
    assert!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                focus,
                tx(52),
                NativeLauncherInputKind::Text,
                "x",
                20
            )
            .is_err()
    );
    p.transport.poll_io(&mut r).unwrap();
    for _ in 0..sent {
        assert_eq!(p.read_content(&mut r), (tx(50), filler.clone()));
    }
    let terminal = [p.read_native(&mut r).1, p.read_native(&mut r).1];
    assert!(
        matches!(terminal.as_slice(),[ShellNativeLauncherRecord::FocusRevoked(v),ShellNativeLauncherRecord::Closed(closed)] if v.binding==focus && closed.opening==7)
    );
    assert!(
        p.transport
            .publish_native_launcher_opening(&r, tx(53), opening())
            .is_err()
    );
    let mut newer = opening();
    newer.opening += 1;
    p.transport
        .publish_native_launcher_opening(&r, tx(54), newer)
        .unwrap();
    assert!(p.transport.native_launcher_focus().is_none());
}

#[test]
fn stale_caller_revision_cannot_override_the_actual_issued_revision() {
    let (mut r, mut p, a, c) = setup();
    initial_focus(&mut r, &mut p, &a, &c);
    input(&mut p, &mut r, NativeLauncherInputKind::Text, "x", 10);
    assert_eq!(
        p.transport
            .service_native_launcher_content(&mut r, context(&a), native(&c), 0),
        Err(ShellTransportError::WrongCandidate)
    );
    assert!(matches!(
        p.transport
            .begin_native_launcher_submission(&mut r, 1, context(&a), native(&c), 0),
        Err(ShellTransportError::WrongCandidate)
    ));
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 2);
}

#[test]
fn old_focus_and_opening_callbacks_cannot_act_on_replacements() {
    let (mut r, mut p, a, c) = setup();
    let focus = initial_focus(&mut r, &mut p, &a, &c);
    let mut wrong = focus;
    wrong.presentation_epoch += 1;
    assert!(
        p.transport
            .issue_native_launcher_input(
                &mut r,
                wrong,
                tx(60),
                NativeLauncherInputKind::Text,
                "x",
                20
            )
            .is_err()
    );
    assert_eq!(p.transport.native_launcher_state().unwrap().1, 1);
    let mut wrong_opening = opening();
    wrong_opening.opening += 1;
    assert!(
        p.transport
            .close_native_launcher(&mut r, wrong_opening, tx(61), ContentReason::Cancelled)
            .is_err()
    );
    assert_eq!(p.transport.native_launcher_focus(), Some(focus));
    p.transport
        .close_native_launcher(&mut r, opening(), tx(62), ContentReason::Cancelled)
        .unwrap();
    p.transport
        .publish_native_launcher_opening(&r, tx(63), wrong_opening)
        .unwrap();
    assert!(
        p.transport
            .close_native_launcher(&mut r, opening(), tx(64), ContentReason::Cancelled)
            .is_err()
    );
    assert_eq!(
        p.transport.native_launcher_state().unwrap().0,
        wrong_opening
    );
}

#[test]
fn closed_input_drain_refuses_late_activation_in_both_ack_orders() {
    for ack_first in [true, false] {
        let (mut r, mut p, allocations, c) = setup();
        initial_focus(&mut r, &mut p, &allocations, &c);
        let event = input(&mut p, &mut r, NativeLauncherInputKind::Accept, "", 100).event;
        let activate = NativeLauncherActivation {
            event,
            slot: 2,
            cause: 1,
        };
        let acknowledgement = NativeLauncherInputAck {
            event,
            disposition: 1,
        };
        if ack_first {
            p.send(&mut r, ShellNativeLauncherRecord::InputAck(acknowledgement));
        }
        p.send(&mut r, ShellNativeLauncherRecord::Activate(activate));
        if !ack_first {
            p.send(&mut r, ShellNativeLauncherRecord::InputAck(acknowledgement));
        }
        p.transport
            .close_native_launcher(&mut r, opening(), tx(80), ContentReason::Cancelled)
            .unwrap();
        p.transport.poll_io(&mut r).unwrap();
        assert!(matches!(
            p.read_native(&mut r).1,
            ShellNativeLauncherRecord::FocusRevoked(_)
        ));
        assert!(matches!(
            p.read_native(&mut r).1,
            ShellNativeLauncherRecord::Closed(_)
        ));
        let mut wrong = opening();
        wrong.opening += 1;
        assert!(
            p.transport
                .service_closed_native_input(&mut r, wrong)
                .is_err()
        );
        assert_eq!(
            p.transport
                .service_closed_native_input(&mut r, opening())
                .unwrap(),
            2
        );
        p.transport.poll_io(&mut r).unwrap();
        let (transaction, ShellNativeLauncherRecord::ActivationOutcome(outcome)) =
            p.read_native(&mut r)
        else {
            panic!()
        };
        assert_eq!(transaction, tx(20));
        assert_eq!(outcome.activation, activate);
        assert_eq!(
            (outcome.status, outcome.reason),
            (2, ContentReason::Stale as u16)
        );
        assert_eq!(p.transport.native_launcher_focus(), None);
        assert_eq!(
            p.transport
                .service_closed_native_input(&mut r, opening())
                .unwrap(),
            0
        );
        no_frame(&mut p, &mut r);
        p.transport.disconnect(&mut r).unwrap();
    }
}

#[test]
fn closed_input_drain_does_not_guess_outcome_of_already_handed_request() {
    let (mut r, mut p, allocations, c) = setup();
    initial_focus(&mut r, &mut p, &allocations, &c);
    let event = input(&mut p, &mut r, NativeLauncherInputKind::Accept, "", 100).event;
    let activation = NativeLauncherActivation {
        event,
        slot: 2,
        cause: 1,
    };
    p.send(&mut r, ShellNativeLauncherRecord::Activate(activation));
    assert_eq!(
        p.transport.poll_native_launcher_activation(&mut r).unwrap(),
        Some((tx(20), activation))
    );
    p.transport
        .close_native_launcher(&mut r, opening(), tx(80), ContentReason::Cancelled)
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::FocusRevoked(_)
    ));
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::Closed(_)
    ));
    assert_eq!(
        p.transport
            .service_closed_native_input(&mut r, opening())
            .unwrap(),
        0
    );
    no_frame(&mut p, &mut r);
    // The original caller supplies its completed decision. This is response
    // custody evidence, not execution of a real application/Session queue.
    p.transport
        .finish_native_launcher_activation(
            &r,
            tx(20),
            &activation,
            NativeLauncherActivationDecision::Admitted,
        )
        .unwrap();
    assert_eq!(
        p.transport
            .service_closed_native_input(&mut r, opening())
            .unwrap(),
        0
    );
    let (_, ShellNativeLauncherRecord::ActivationOutcome(outcome)) = p.read_native(&mut r) else {
        panic!()
    };
    assert_eq!(outcome.activation, activation);
    assert_eq!(outcome.status, 1);
    assert!(
        p.transport
            .finish_native_launcher_activation(
                &r,
                tx(20),
                &activation,
                NativeLauncherActivationDecision::Stale
            )
            .is_err()
    );
    no_frame(&mut p, &mut r);
    p.transport.disconnect(&mut r).unwrap();
}

#[test]
fn closed_input_drain_reports_departed_peer_without_disposing_the_grant() {
    let mut r = empty();
    let mut p = Peer::connected(&mut r);
    assert_eq!(p.transport.native_launcher_closed_opening(), None);
    p.transport
        .close_native_launcher(&mut r, opening(), tx(80), ContentReason::Cancelled)
        .unwrap();
    p.transport.poll_io(&mut r).unwrap();
    assert!(matches!(
        p.read_native(&mut r).1,
        ShellNativeLauncherRecord::Closed(_)
    ));
    assert_eq!(
        p.transport.native_launcher_closed_opening(),
        Some(opening())
    );
    p.shutdown();
    assert_eq!(
        p.transport.service_closed_native_input(&mut r, opening()),
        Err(ShellTransportError::NotConnected)
    );
    assert_eq!(p.transport.content_grant(), Some(GRANT));
    p.transport.disconnect(&mut r).unwrap();
}
