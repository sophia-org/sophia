use super::*;
use crate::live_session::c_sdk_fixture_process::Scratch;
use sophia_protocol::{ControlCommand, ControlOutcome, ControlOwner};
use sophia_runtime::{ControlService, ControlTicket};

fn visit(scripting: &mut LiveControlState, wm: &mut LiveWmSession) {
    scripting.service(
        Some(wm),
        &PersistentLiveLayout::default(),
        sophia_engine::HeadlessOutput::deterministic(),
        &crate::session_lock::SessionLockState::new(),
        false,
        None,
    );
}

fn request(scripting: &mut LiveControlState, wm: &mut LiveWmSession) -> ControlTicket {
    let ticket = ControlTicket::by_session(
        scripting.catalog.generation,
        ControlCommand {
            owner: ControlOwner::Session,
            name: "reload-profile".into(),
        },
    )
    .unwrap();
    scripting.next = Some(ticket.clone());
    visit(scripting, wm);
    ticket
}

fn start(root: &Scratch, wm: &mut LiveWmSession) -> (LiveControlState, ControlTicket) {
    let service = ControlService::bind_files(&root.0).unwrap();
    let mut scripting = LiveControlState::with_service(Some(service));
    visit(&mut scripting, wm);
    let ticket = request(&mut scripting, wm);
    assert!(scripting.take_session_requests().reload_profile);
    (scripting, ticket)
}

#[test]
fn deferred_control_reload_keeps_its_place_across_service_turns() {
    let mut fixture = ReloadFixture::new();
    let root = Scratch::new();
    let (mut scripting, ticket) = start(&root, &mut fixture.wm);
    visit(&mut scripting, &mut fixture.wm);
    scripting.settle_reload(DesktopProfileReloadOutcome::Deferred, &fixture.wm);
    let second = request(&mut scripting, &mut fixture.wm);
    assert_eq!(second.outcome(), Some(ControlOutcome::Overloaded));
    assert!(!scripting.take_session_requests().reload_profile);
    assert_eq!(ticket.outcome(), None);
    scripting.settle_reload(DesktopProfileReloadOutcome::Unchanged, &fixture.wm);
    assert_eq!(ticket.outcome(), Some(ControlOutcome::Unchanged));
}

fn replacing(root: &Scratch) -> (ReloadFixture, LiveControlState, ControlTicket) {
    let mut fixture = ReloadFixture::new();
    fixture.save("/old/command", None);
    assert_eq!(fixture.reload(), DesktopProfileReloadOutcome::Applied);
    let (mut scripting, ticket) = start(root, &mut fixture.wm);
    fixture.save("/new/command", Some("grid"));
    let outcome = fixture.reload();
    assert_eq!(outcome, DesktopProfileReloadOutcome::RestartRequired);
    scripting.settle_reload(outcome, &fixture.wm);
    fixture.replacement_started();
    (fixture, scripting, ticket)
}

fn accept(fixture: &mut ReloadFixture) {
    assert_eq!(
        fixture.stage_configuration(&fixture.configuration()),
        sophia_protocol::PolicyProjectionOutcome::Committed
    );
    fixture.settle(true);
}

#[test]
fn an_unrelated_reload_does_not_take_the_ticket_waiting_for_replacement() {
    for rollback in [false, true] {
        let root = Scratch::new();
        let (mut fixture, mut scripting, ticket) = replacing(&root);

        // An automatic reload arrives while policy acceptance is still pending.
        let retry = fixture.reload();
        assert_eq!(retry, DesktopProfileReloadOutcome::Deferred);
        scripting.settle_reload(retry, &fixture.wm);
        visit(&mut scripting, &mut fixture.wm);
        assert_eq!(ticket.outcome(), None);

        let expected = if rollback {
            fixture.wm.rollback_desktop_reload().unwrap();
            ControlOutcome::Rejected
        } else {
            accept(&mut fixture);
            ControlOutcome::Completed
        };
        visit(&mut scripting, &mut fixture.wm);
        assert_eq!(ticket.outcome(), Some(expected));
    }
}

#[test]
fn a_second_replacement_in_the_same_turn_cannot_change_the_first_result() {
    let root = Scratch::new();
    let (mut fixture, mut scripting, ticket) = replacing(&root);
    accept(&mut fixture);
    scripting.settle_replacement(&fixture.wm);
    assert_eq!(ticket.outcome(), Some(ControlOutcome::Completed));

    fixture.save("/third/command", None);
    let next = fixture.reload();
    assert_eq!(next, DesktopProfileReloadOutcome::RestartRequired);
    scripting.settle_reload(next, &fixture.wm);
    fixture.wm.rollback_desktop_reload().unwrap();
    visit(&mut scripting, &mut fixture.wm);
    assert_eq!(ticket.outcome(), Some(ControlOutcome::Completed));
    assert!(scripting.reloading.is_none());
}
