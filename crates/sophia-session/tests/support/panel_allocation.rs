#![cfg(test)]
use super::*;
#[path = "panel_cover_release.rs"]
mod cover_release;

fn request() -> Request {
    let output = HeadlessOutput::deterministic();
    (
        TransactionId::from_raw(3),
        ContentAllocationRequest {
            grant: ContentGrant {
                connection_epoch: 1,
                content_grant_epoch: 2,
            },
            output: ContentOutputId {
                id: output.id.raw(),
                generation: 1,
            },
            allocation_request_id: 1,
            operation: 1,
            role: 1,
            edge: 1,
            prior: Default::default(),
            parent: Default::default(),
            parent_presentation_epoch: 0,
            anchor_parent_rect: Default::default(),
            desired_width: output.size.width as u32,
            desired_height: 24,
            margins: Default::default(),
        },
    )
}

#[test]
fn waiting_for_the_worker_never_mints_another_allocation() {
    let mut content = LiveContentSession::new(true, true, Some(24));
    let mut opening = None;
    let outputs = [HeadlessOutput::deterministic()];
    for _ in 0..3 {
        content
            .resolve_sheet(&mut opening, request(), &outputs)
            .unwrap();
    }
    assert_eq!(opening.as_ref().unwrap().snapshot.allocation.id, 1);
    assert_eq!(content.next_allocation_id, 2);
}

#[test]
fn a_replaced_request_cannot_inherit_a_prepared_destination() {
    let mut content = LiveContentSession::new(true, true, Some(24));
    let mut opening = None;
    let outputs = [HeadlessOutput::deterministic()];
    content
        .resolve_sheet(&mut opening, request(), &outputs)
        .unwrap();
    for change in 0..5 {
        let mut other = request();
        match change {
            0 => other.0 = TransactionId::from_raw(4),
            1 => other.1.output.generation += 1,
            2 => other.1.allocation_request_id += 1,
            3 => other.1.grant.content_grant_epoch += 1,
            _ => other.1.desired_height -= 1,
        }
        assert!(
            content
                .resolve_sheet(&mut opening, other, &outputs)
                .is_err()
        );
    }
    assert_eq!(content.next_allocation_id, 2);
}

#[test]
fn a_change_of_output_or_scale_does_not_reuse_the_opening() {
    let mut content = LiveContentSession::new(true, true, Some(24));
    let mut opening = None;
    let first = HeadlessOutput::deterministic();
    content
        .resolve_sheet(&mut opening, request(), &[first])
        .unwrap();
    let mut scaled = first;
    scaled.scale += 1;
    let mut resized = first;
    resized.size.height += 1;
    let mut other = first;
    other.id = OutputId::from_raw(9);
    for outputs in [
        vec![first, other],
        vec![],
        vec![other],
        vec![resized],
        vec![scaled],
    ] {
        assert_eq!(
            content.resolve_sheet(&mut opening, request(), &outputs),
            Err("outputs_changed")
        );
    }
    assert_eq!(content.next_allocation_id, 2);
}

#[test]
fn only_a_single_top_panel_can_reserve_the_first_allocation() {
    let mut content = LiveContentSession::new(true, true, Some(24));
    let mut opening = None;
    let output = HeadlessOutput::deterministic();
    for change in 0..6 {
        let mut r = request();
        match change {
            0 => r.1.operation = 2,
            1 => r.1.role = 2,
            2 => r.1.edge = 3,
            3 => r.1.desired_width -= 1,
            4 => r.1.desired_height += 1,
            _ => r.1.output.generation += 1,
        }
        assert!(content.resolve_sheet(&mut opening, r, &[output]).is_err());
    }
    assert!(opening.is_none());
    assert_eq!(content.next_allocation_id, 1);
}

#[test]
fn a_lock_before_the_first_request_preserves_the_remaining_budget() {
    use std::time::Duration;
    let start = Instant::now();
    let at = |n| start + Duration::from_secs(n);
    let wake = sophia_wake::Wake::new().unwrap();
    let mut sheet = Sheet {
        grant: request().1.grant,
        output: HeadlessOutput::deterministic(),
        node: LiveRenderDeviceIdentitySnapshot {
            node: "renderD128".into(),
            device: 1,
            inode: 2,
            device_number: 3,
            physical_device: "unused".into(),
        },
        budget: ImageBudget::new(0),
        supervision: None,
        verifier: None,
        wake: wake.notifier(),
        clock: Some(PanelClock::new(start)),
        covered: false,
        opening: None,
        running: None,
        stopped: None,
    };
    sheet.cover(true, at(8));
    sheet.cover(true, at(15));
    assert!(sheet.clock.as_ref().unwrap().deadline().is_none());
    sheet.cover(false, at(40));
    assert_eq!(sheet.clock.as_ref().unwrap().deadline(), Some(at(42)));
    sheet.cover(true, at(41));
    sheet.cover(false, at(75));
    let transferred = sheet.clock.take().unwrap();
    assert_eq!(transferred.deadline(), Some(at(76)));
    assert_eq!(transferred.expired(at(76)), Some("first_shown"));
    sheet.stop("outputs_changed");
    sheet.stop("attempt_ended");
    assert_eq!(sheet.stopped, Some("outputs_changed"));
}
// Supply only Session's sheet state. No worker or fresh destination exists.
impl LiveContentSession {
    pub(in crate::live_session) fn supply_sheet_for_cover(
        &mut self,
        grant: ContentGrant,
        output: HeadlessOutput,
        wake: sophia_wake::Notifier,
    ) {
        self.sheet = Some(Box::new(Sheet {
            grant,
            output,
            node: LiveRenderDeviceIdentitySnapshot {
                node: "renderD128".into(),
                device: 1,
                inode: 1,
                device_number: 1,
                physical_device: Default::default(),
            },
            budget: ImageBudget::new(EXTENT),
            supervision: None,
            verifier: None,
            wake,
            clock: Some(PanelClock::new(Instant::now())),
            covered: false,
            opening: None,
            running: None,
            stopped: None,
        }));
    }
}

#[test]
fn sheet_recovery_is_reported_only_for_the_first_shown_successor() {
    let new = || LiveContentSession::new(true, true, Some(24));
    let mut bar = new();
    let grant = request().1.grant;
    let wake = sophia_wake::Wake::new().unwrap();
    bar.supply_sheet_for_cover(grant, HeadlessOutput::deterministic(), wake.notifier());
    let mut early = new();
    early.inherit_work_area(&mut bar);
    assert!(bar.sheet.is_none());
    let mut successor = new();
    successor.inherit_work_area(&mut early);
    let old = successor.sheet_retirement.as_mut().unwrap();
    assert!(!old.recovery(grant));
    let next = ContentGrant {
        connection_epoch: grant.connection_epoch + 1,
        content_grant_epoch: grant.content_grant_epoch + 1,
    };
    assert!(old.recovery(next));
    assert!(!old.recovery(next));
    let mut ordinary = new();
    ordinary.inherit_work_area(&mut successor);
    assert!(!ordinary.sheet_retirement.as_mut().unwrap().recovery(next));
}
