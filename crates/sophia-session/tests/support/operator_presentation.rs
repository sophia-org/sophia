use super::*;
use crate::live_session::operator_trial_display::{DisplayChange, pause};
use crate::live_session::preempt_operator;
use sophia_protocol::{InputEventKind, InputEventPacket};

#[test]
fn personal_review_shows_the_whole_scope_or_refuses_it() {
    // Eight fixed lines at enrollment leave sixteen for the command list.
    for (count, width) in [(16, 2), (17, 2), (1, 124), (1, 125)] {
        let (_f, mut seat, lock, mut catalog) = fixture();
        let _console = owner::console(&mut seat);
        catalog.commands = (0..count)
            .map(|i| ControlCommand {
                owner: ControlOwner::Policy,
                name: format!("{i:0width$}"),
            })
            .collect();
        let who = Signer::new(42);
        let mut policy = who.policy(catalog.clone());
        policy.inspection = NonZeroU64::new(71);
        who.prove(&mut seat, Request::Enroll(policy), &lock, &catalog);
        if count > 16 || width > 124 {
            assert!(seat.pending_notice().is_err());
            continue;
        }
        let mut display = TrialDisplay::new();
        if width == 124 {
            // The label is legal but cannot fit this mode without clipping.
            let notice = seat.pending_notice().unwrap();
            assert!(display.set_notice(Some(notice)).is_err());
            assert!(display.presented().is_none());
            continue;
        }
        let shown = seat.present_on(&mut display).unwrap().unwrap();
        let lines = shown.presented_lines();
        assert_eq!(lines.len(), 24);
        assert_eq!(
            lines[5],
            "Read window layout, focus and changes  |  Generation 71  |  No titles or pixels"
        );
        assert_eq!(lines[6], "Allowed commands: 16  |  Catalog 5");
        for (index, command) in catalog.commands.iter().enumerate() {
            assert_eq!(lines[7 + index], format!("  > {}", command.name));
        }
    }
}

impl TrialDisplay {
    pub(in crate::live_session) fn new() -> Self {
        Self::try_new().unwrap()
    }

    pub(in crate::live_session) fn show(&mut self, seat: &mut AuthenticatedSeat) {
        self.install(seat);
        seat.track_notice(self.receipt()).unwrap();
    }

    fn install(&mut self, seat: &mut AuthenticatedSeat) {
        OperatorDisplay::set_notice(self, Some(seat.pending_notice().unwrap())).unwrap();
        assert!(self.receipt().confirms(&seat.pending_notice().unwrap()));
    }

    pub(in crate::live_session) fn receipt(
        &mut self,
    ) -> sophia_backend_live::PresentedSessionNotice<'_> {
        self.presented().unwrap()
    }

    pub(in crate::live_session) fn clear(&mut self) {
        self.set_notice(None).unwrap();
    }
}

#[test]
fn unavailable_button_shows_status_without_opening_a_review() {
    let (_f, mut seat, lock, catalog) = fixture();
    let _console = owner::console(&mut seat);
    let mut display = TrialDisplay::new();
    seat.test_button();
    seat.assistant_unavailable();
    assert!(seat.needs_notice());
    assert!(seat.present_on(&mut display).unwrap().is_none());
    assert_eq!(
        display.receipt().presented_lines(),
        ["Assistant unavailable for this login"]
    );
    assert!(!seat.reviewing_locally() && !seat.admission_pending() && !seat.button_pending());
    assert!(seat.try_request(&lock, catalog.generation).is_none());
    let motion = InputEventPacket {
        kind: InputEventKind::PointerMotion,
        ..pause(2, false)
    };
    let mut events = vec![motion.clone()];
    preempt_operator(Some(&mut seat), &mut Default::default(), &mut events);
    assert_eq!(events, [motion]);
    assert!(seat.needs_notice());
    seat.interrupt();
    assert!(!seat.needs_notice());
}

#[test]
fn owner_waits_for_a_delayed_head_then_requires_continuous_display() {
    let (_f, mut seat, lock, catalog) = fixture();
    let who = Signer::new(42);
    let mut display = TrialDisplay::new();
    let last = TrialDisplay::outputs()[1].id;
    display.delay = Some(last);
    who.enroll(&mut seat, who.policy(catalog.clone()), &lock, &catalog);
    let approved = who.prove(&mut seat, who.request(), &lock, &catalog);
    assert!(seat.needs_notice());
    assert!(seat.present_on(&mut display).unwrap().is_none());
    display.complete_mirror(last);
    let receipt = seat.present_on(&mut display).unwrap().unwrap();
    let indicator = seat
        .settle_visible(receipt, &approved, Decision::ApproveOnce, &lock, &catalog)
        .unwrap()
        .unwrap();
    assert!(seat.present_on(&mut display).unwrap().is_none());
    display.complete_mirror(last);
    assert!(seat.present_on(&mut display).unwrap().is_some());
    display.clear();
    assert!(seat.present_on(&mut display).is_err());
    seat.observe(&lock, catalog.generation);
    assert!(!seat.needs_notice());
    assert!(seat.presented(&indicator, None, &lock, &catalog).is_err());
}

#[test]
fn display_loss_blocks_dispatched_commands_until_fresh_review_and_indicator() {
    for change in [
        None,
        Some(DisplayChange::Rebind),
        Some(DisplayChange::Suspend),
    ] {
        notice_withdrawal(change);
    }
}

fn notice_withdrawal(change: Option<DisplayChange>) {
    let (_f, mut seat, lock, catalog) = fixture();
    let who = Signer::new(42);
    let mut display = TrialDisplay::new();
    assert!(seat.pending_notice().is_err());
    let statement = who.prove(
        &mut seat,
        Request::Enroll(who.policy(catalog.clone())),
        &lock,
        &catalog,
    );
    display.show(&mut seat);
    assert!(
        seat.settle_visible(
            display.receipt(),
            &statement,
            Decision::ConfirmEnrollment,
            &lock,
            &catalog
        )
        .unwrap()
        .is_none()
    );

    let admission = who.prove(&mut seat, who.request(), &lock, &catalog);
    let _ = seat.pending_notice().unwrap();
    assert!(
        seat.settle_visible(
            display.receipt(),
            &admission,
            Decision::InvokeStandingAssistant,
            &lock,
            &catalog
        )
        .is_err()
    );
    display.show(&mut seat);
    let indicator = seat
        .settle_visible(
            display.receipt(),
            &admission,
            Decision::InvokeStandingAssistant,
            &lock,
            &catalog,
        )
        .unwrap()
        .unwrap();
    let _ = seat.pending_notice().unwrap();
    assert!(
        seat.presented_visible(display.receipt(), &indicator, None, &lock, &catalog)
            .is_err()
    );
    display.show(&mut seat);
    let streams = seat
        .presented_visible(display.receipt(), &indicator, None, &lock, &catalog)
        .unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), catalog);
    let command = catalog.commands[0].clone();
    let child = std::thread::spawn(move || {
        let result = client.invoke(command);
        assert!(result.is_err() || result.unwrap().1 == sophia_protocol::ControlOutcome::Denied);
        assert!(client.commands().is_err());
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let ticket = loop {
        if let Some(ticket) = seat.try_request(&lock, catalog.generation) {
            break ticket;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    };
    while !ticket.claim() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    // No seat tick between display loss and the already dispatched command's commit.
    if change.is_some() {
        display.request.set(change);
        assert!(display.presented().is_none());
        assert!(display.request.get().is_none());
    } else {
        display.clear();
    }
    assert!(!ticket.commit_operator(catalog.generation, || panic!("committed after loss")));
    child.join().unwrap();
    seat.observe(&lock, catalog.generation);
    assert!(!seat.needs_notice());
    let fresh = who.prove(&mut seat, who.request(), &lock, &catalog);
    display.show(&mut seat);
    let current = seat
        .settle_visible(
            display.receipt(),
            &fresh,
            Decision::ApproveOnce,
            &lock,
            &catalog,
        )
        .unwrap()
        .unwrap();
    display.show(&mut seat);
    let streams = seat
        .presented_visible(display.receipt(), &current, None, &lock, &catalog)
        .unwrap();
    drop(indicator);
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), catalog);
}

#[test]
fn owner_reply_requires_continuous_coverage_of_one_installation() {
    let (_f, mut seat, lock, catalog) = fixture();
    let who = Signer::new(42);
    let mut display = TrialDisplay::new();
    let mut other = TrialDisplay::new();
    let statement = who.prove(
        &mut seat,
        Request::Enroll(who.policy(catalog.clone())),
        &lock,
        &catalog,
    );
    let approve = |seat: &mut AuthenticatedSeat, display: &mut TrialDisplay| {
        seat.settle_visible(
            display.receipt(),
            &statement,
            Decision::ConfirmEnrollment,
            &lock,
            &catalog,
        )
    };
    display.install(&mut seat);
    assert!(approve(&mut seat, &mut display).is_err());
    seat.track_notice(display.receipt()).unwrap();
    other.install(&mut seat);
    assert!(seat.track_notice(other.receipt()).is_err());
    assert!(approve(&mut seat, &mut other).is_err());
    display.clear();
    display.install(&mut seat);
    assert!(approve(&mut seat, &mut display).is_err());
    seat.observe(&lock, catalog.generation);
    assert!(seat.pending_notice().is_err());
    assert!(
        seat.begin(who.request(), who.peer(), &lock, &catalog)
            .is_err()
    );

    who.enroll(&mut seat, who.policy(catalog.clone()), &lock, &catalog);
    let admit = who.prove(&mut seat, who.request(), &lock, &catalog);
    display.show(&mut seat);
    let indicator = seat
        .settle_visible(
            display.receipt(),
            &admit,
            Decision::ApproveOnce,
            &lock,
            &catalog,
        )
        .unwrap()
        .unwrap();
    display.show(&mut seat);
    display.clear();
    display.install(&mut seat);
    assert!(
        seat.presented_visible(display.receipt(), &indicator, None, &lock, &catalog)
            .is_err()
    );
    seat.observe(&lock, catalog.generation);
    assert!(seat.pending_notice().is_err());
}

#[test]
fn transport_loss_before_approval_or_after_issue_ends_only_its_attempt() {
    let (_f, mut seat, lock, catalog) = fixture();
    let who = Signer::new(22);
    let enroll = || Request::Enroll(who.policy(catalog.clone()));
    let dead = who.peer();
    who.disconnect();
    assert!(seat.begin(enroll(), dead, &lock, &catalog).is_err());
    let lost = who.prove(&mut seat, enroll(), &lock, &catalog);
    who.disconnect();
    assert!(
        seat.settle(&lost, Decision::ConfirmEnrollment, &lock, &catalog)
            .is_err()
    );
    who.enroll(&mut seat, who.policy(catalog.clone()), &lock, &catalog);
    let review = |seat: &mut AuthenticatedSeat| {
        let s = who.prove(seat, who.request(), &lock, &catalog);
        seat.settle(&s, Decision::ApproveOnce, &lock, &catalog)
            .unwrap()
            .unwrap()
    };
    let lost = review(&mut seat);
    who.disconnect();
    assert!(seat.presented(&lost, None, &lock, &catalog).is_err());
    let current = review(&mut seat);
    let streams = seat.presented(&current, None, &lock, &catalog).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    // Ending the earlier enrollment transport cannot revoke this admission.
    who.relays
        .borrow_mut()
        .remove(0)
        .shutdown(std::net::Shutdown::Both)
        .unwrap();
    assert_eq!(client.commands().unwrap(), catalog);
    who.disconnect();
    // The relay process and indicator are still alive. No owner poll.
    assert!(client.commands().is_err());
}

#[test]
fn stale_indicators_cannot_open_or_end_a_later_grant() {
    let (_f, mut seat, lock, c) = fixture();
    let a = Signer::new(1);
    a.enroll(&mut seat, a.policy(c.clone()), &lock, &c);
    let review = |seat: &mut AuthenticatedSeat| {
        let s = a.prove(seat, a.request(), &lock, &c);
        let indicator = seat
            .settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
            .unwrap()
            .unwrap();
        assert!(indicator.statement() == &s);
        assert!(seat.settle(&s, Decision::ApproveOnce, &lock, &c).is_err());
        indicator
    };
    let old = review(&mut seat);
    seat.indicator_lost(&old);
    assert!(seat.presented(&old, None, &lock, &c).is_err());
    let current = review(&mut seat);
    assert!(seat.presented(&old, None, &lock, &c).is_err());
    let streams = seat.presented(&current, None, &lock, &c).unwrap();
    assert!(seat.presented(&current, None, &lock, &c).is_err());
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    seat.indicator_lost(&old);
    assert_eq!(client.commands().unwrap(), c);
    // No intervening Seat poll or explicit revocation.
    drop(current);
    assert!(client.commands().is_err());
}

#[test]
fn lock_or_catalog_change_during_display_wait_prevents_issuance() {
    let (_f, mut seat, mut lock, c) = fixture();
    let a = Signer::new(1);
    a.enroll(&mut seat, a.policy(c.clone()), &lock, &c);
    for change in 0..3 {
        let s = a.prove(&mut seat, a.request(), &lock, &c);
        let mut stale = s.clone();
        stale.lease_ms += 1;
        assert!(
            seat.settle(&stale, Decision::ApproveOnce, &lock, &c)
                .is_err()
        );
        let display = seat
            .settle(&s, Decision::ApproveOnce, &lock, &c)
            .unwrap()
            .unwrap();
        let mut changed = c.clone();
        match change {
            0 => changed.commands.clear(),
            1 => changed.generation += 1,
            _ => {
                lock.lock().unwrap();
            }
        }
        assert!(seat.presented(&display, None, &lock, &changed).is_err());
        assert!(seat.presented(&display, None, &lock, &c).is_err());
    }
}

#[test]
fn local_pause_precedes_routing_and_withdraws_only_the_current_consent() {
    let (_f, mut seat, lock, c) = fixture();
    let a = Signer::new(1);
    let b = Signer::new(2);
    for signer in [&a, &b] {
        signer.enroll(&mut seat, signer.policy(c.clone()), &lock, &c);
    }
    let invoke = |seat: &mut AuthenticatedSeat, signer: &Signer| {
        let s = signer.prove(seat, signer.request(), &lock, &c);
        seat.settle(&s, Decision::InvokeStandingAssistant, &lock, &c)
    };
    let mut held = Default::default();
    let motion = InputEventPacket {
        kind: InputEventKind::PointerMotion,
        ..pause(2, false)
    };
    let first = invoke(&mut seat, &a).unwrap().unwrap();
    let mut events = vec![motion.clone()];
    preempt_operator(Some(&mut seat), &mut held, &mut events);
    assert!(seat.presented(&first, None, &lock, &c).is_err());
    // Ordinary physical activity kept standing consent.
    let display = invoke(&mut seat, &a).unwrap().unwrap();
    let streams = seat.presented(&display, None, &lock, &c).unwrap();
    let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
    assert_eq!(client.commands().unwrap(), c);
    let mut events = vec![
        motion.clone(),
        pause(1, true),
        pause(1, true),
        pause(2, false),
    ];
    preempt_operator(Some(&mut seat), &mut held, &mut events);
    assert_eq!(events, [motion, pause(2, false)]);
    assert!(client.commands().is_err());
    assert!(invoke(&mut seat, &a).is_err());
    let mut events = vec![pause(1, false)];
    preempt_operator(None, &mut held, &mut events);
    assert!(events.is_empty() && held.is_empty());
    let display = invoke(&mut seat, &b).unwrap().unwrap();
    let mut events = vec![
        pause(1, true),
        InputEventPacket {
            kind: InputEventKind::DeviceRemoved,
            ..pause(1, false)
        },
    ];
    preempt_operator(Some(&mut seat), &mut held, &mut events);
    assert!(held.is_empty());
    assert_eq!(events.len(), 1);
    assert!(seat.presented(&display, None, &lock, &c).is_err());
    assert!(invoke(&mut seat, &b).is_err());
    let mut events = vec![pause(1, true), pause(1, false)];
    preempt_operator(Some(&mut seat), &mut held, &mut events);
    assert_eq!(events.len(), 2);
}
