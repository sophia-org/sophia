//! What happens today to a credited record behind an unacknowledged journal
//! (t405). These tests record behaviour. They do not decide whether the code
//! or the contract should change.
//!
//! Three separate steps, each asserted on its own:
//! - admission: the send returned `Ok` and the output queue owns the record;
//! - publication: the record is in the journal, where the peer can read it;
//! - acknowledgement: the peer released it, which alone frees journal room.
//!
//! `docs/sophia-shell-files.md`, "Events, snapshots and acknowledgement":
//!
//! | Contract text | Observed here |
//! | --- | --- |
//! | "Credited records never wait." | An admitted Action stays unpublished until an acknowledgement (`Outputs` and history tests) |
//! | "every promised response always has space" | There is room the queue head blocks (`Outputs` test), or no room at all (history test) |
//! | The other 192 places hold "allocation invalidation" and "content actions" | Both are control records and use the reserve |
use super::*;
use crate::ContentAllocationSnapshot;
use std::time::{Duration, Instant};

/// The stall limit, written out so a change to it fails here.
const STALL: Duration = Duration::from_millis(2000);
const TICK: Duration = Duration::from_millis(1);

fn action(transport: &ShellSessionTransport, event_id: u64) -> ContentAction {
    ContentAction {
        grant: transport.state.content_grant.unwrap(),
        output: ContentOutputId {
            id: 1,
            generation: 1,
        },
        candidate_generation: 1,
        presentation_epoch: 1,
        interaction_generation: 1,
        allocation: ContentAllocationId {
            id: 1,
            generation: 1,
        },
        target_id: 1,
        target_generation: 1,
        action_id: 1,
        event_id,
        kind: 1,
        reason: 0,
    }
}

/// Records published and not yet acknowledged, whether or not they were read.
fn published(transport: &mut ShellSessionTransport) -> usize {
    let files = transport.state.files_mut().unwrap();
    files.export().journal().records()
}

/// Whether the journal alone would take one more record of this size.
fn journal_fits(transport: &mut ShellSessionTransport, size: usize, credited: bool) -> bool {
    let files = transport.state.files_mut().unwrap();
    files.export().journal().fits(size, credited)
}

/// The size of `action` as one whole journal record.
fn record_bytes(transaction: u64, action: &ContentAction) -> usize {
    let (_, body) = native(transaction, action);
    SHELL_FILE_HEADER_BYTES + body.len()
}

fn native(transaction: u64, action: &ContentAction) -> (ShellFileKind, Vec<u8>) {
    OutboundRecord::Content(
        TransactionId::from_raw(transaction),
        ShellContentRecord::Action(action.clone()),
    )
    .native()
    .unwrap()
}

fn assert_action(event: &[u8], sequence: u64, transaction: u64, action: &ContentAction) {
    let record = decode_shell_file_record_at_revision(event, ShellFileClass::Event, 8).unwrap();
    let (kind, body) = native(transaction, action);
    assert_eq!(record.header.kind, kind);
    assert_eq!(record.header.sequence, sequence);
    assert_eq!(record.body, body);
}

/// Session skips unchanged facts. Repeating them here fills the journal; it
/// does not claim that Session would.
fn publish_outputs(t: &mut ShellSessionTransport, generation: u64) {
    t.publish_content_output_facts(
        TransactionId::from_raw(generation),
        generation,
        vec![ContentOutputFactsEntry {
            output: ContentOutputId {
                id: 1,
                generation: 1,
            },
            local_width: 100,
            local_height: 100,
            scale_numerator: 1,
            scale_denominator: 1,
            scale_generation: 1,
        }],
    )
    .unwrap();
}

/// Publishes `Outputs` until the ordinary part of the journal is full. The
/// queue is empty afterwards. Returns the last generation published.
fn fill_ordinary(t: &mut ShellSessionTransport) -> u64 {
    let general = SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS;
    for generation in 1..=u64::from(general) {
        publish_outputs(t, generation);
        assert!(Peer::drain(&mut t.state));
    }
    assert_eq!(published(t), usize::from(general));
    u64::from(general)
}

fn last_progress(t: &mut ShellSessionTransport) -> Instant {
    let files = t.state.files_mut().unwrap();
    files.export().journal().last_progress()
}

/// One owner visit at a supplied time: whether the peer closed, and whether
/// the queue is blocked.
fn visit(
    t: &mut ShellSessionTransport,
    serve_input: bool,
    now: Instant,
) -> Result<(bool, bool), ShellTransportError> {
    let files = t.state.wire.as_mut().unwrap();
    ShellComponentTransport::turn_files(files, &mut t.state.output, serve_input, now, None)
}

/// The peer reads but does not acknowledge. `Outputs` may not use the terminal
/// reserve, so it waits at the queue head and holds back an Action that may.
#[test]
fn an_admitted_action_waits_behind_queued_outputs_while_the_reserve_is_free() {
    let general = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS);
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    let last = fill_ordinary(t) + 1;

    // Admission: both sends succeed and the queue owns both records.
    publish_outputs(t, last);
    let action = action(t, 1);
    t.send_content_action(TransactionId::from_raw(500), &action)
        .unwrap();
    assert_eq!(t.state.output.records(), 2);

    // Publication: neither happens, though the journal has room for the Action.
    let size = record_bytes(500, &action);
    assert!(journal_fits(t, size, true));
    assert!(!journal_fits(t, size, false));
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general, 2));

    // Reading is not acknowledgement, and frees nothing.
    let first = peer.read(&mut t.state, 1);
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general, 2));

    // One acknowledgement lets both be published, in admission order.
    peer.ack(&mut t.state, &first[0]);
    assert_eq!((published(t), t.state.output.records()), (general - 1, 2));
    assert!(Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (general + 1, 0));
    let rest = peer.read(&mut t.state, general + 1);
    let outputs = decode_shell_file_object_published(&rest[general - 1]).unwrap();
    assert_eq!(outputs.object, ShellFileKind::Outputs);
    assert_eq!(outputs.generation, last);
    assert_action(&rest[general], last + 1, 500, &action);

    // Published and read, but retained until the peer acknowledges.
    assert_eq!(published(t), general + 1);
    peer.ack(&mut t.state, &rest[general]);
    assert_eq!(published(t), 0);
    peer.quiet(&mut t.state);
}

/// Publishing a record ends its charge against the 64 control credits, but it
/// keeps its journal place until acknowledged. Actions and their cancellations
/// alone can therefore fill the journal, with no ordinary record in it.
#[test]
fn an_admitted_action_waits_when_unacknowledged_actions_fill_the_journal() {
    let all = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS);
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    // Session sends each cancellation when its Action's deadline passes. Here
    // it follows at once, so the fill makes no claim about time.
    for event_id in 1..=all as u64 / 2 {
        let mut value = action(t, event_id);
        for kind in [1, 3] {
            value.kind = kind;
            t.send_content_action(TransactionId::from_raw(event_id), &value)
                .unwrap();
            assert!(Peer::drain(&mut t.state));
        }
    }
    assert_eq!((published(t), t.state.output.records()), (all, 0));

    // Admission: all 64 credits are free, and the next Action is accepted.
    assert!(t.state.control_capacity_available(&t.content_epochs, 64));
    let next = all as u64 / 2 + 1;
    let action = action(t, next);
    t.send_content_action(TransactionId::from_raw(next), &action)
        .unwrap();
    assert_eq!(t.state.output.records(), 1);

    // Publication: the record count refuses it, not the byte bound.
    let size = record_bytes(next, &action);
    let (_, bounds) =
        super::super::super::files::role_bounds(Some(crate::ContentStoreProfile::Legacy));
    assert!((all + 1) * size <= bounds.bytes);
    assert!(!journal_fits(t, size, true));
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 1));

    // Reading is not acknowledgement, and frees nothing.
    let first = peer.read(&mut t.state, 1);
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 1));

    // One acknowledgement frees one place, which the waiting Action takes.
    peer.ack(&mut t.state, &first[0]);
    assert_eq!((published(t), t.state.output.records()), (all - 1, 1));
    assert!(Peer::drain(&mut t.state));
    assert_eq!((published(t), t.state.output.records()), (all, 0));
    let rest = peer.read(&mut t.state, all);
    assert_action(&rest[all - 1], all as u64 + 1, next, &action);

    // Published and read, but retained until the peer acknowledges.
    assert_eq!(published(t), all);
    peer.ack(&mut t.state, &rest[all - 1]);
    assert_eq!(published(t), 0);
    peer.quiet(&mut t.state);
}

/// An acknowledgement that advances restarts the limit of a queue that stays
/// blocked. Neither a read nor a repeated acknowledgement moves it.
#[test]
fn a_blocked_queue_closes_two_seconds_after_the_last_acknowledged_progress() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    let last = fill_ordinary(t);
    let general = published(t);
    // Two `Outputs`, so that one acknowledgement leaves the queue blocked.
    publish_outputs(t, last + 1);
    publish_outputs(t, last + 2);
    let action = action(t, 1);
    t.send_content_action(TransactionId::from_raw(500), &action)
        .unwrap();
    let start = last_progress(t);
    assert_eq!(visit(t, true, start), Ok((false, true)));
    assert_eq!(visit(t, true, start + STALL - TICK), Ok((false, true)));
    assert_eq!((published(t), t.state.output.records()), (general, 3));

    // Reading everything published is not progress.
    let read = peer.read(&mut t.state, general);
    assert_eq!(last_progress(t), start);
    assert_eq!(visit(t, true, start + STALL - TICK), Ok((false, true)));
    // A role visit never judges the limit, because it served no input.
    assert_eq!(visit(t, false, start + STALL), Ok((false, true)));
    // An owner would now close the connection. The check itself changes
    // nothing, so the same fixture can show what progress does instead.
    assert_eq!(
        visit(t, true, start + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );

    // An acknowledgement that advances restarts the time, although the queue
    // is still blocked behind the second `Outputs`.
    peer.ack(&mut t.state, &read[0]);
    let advanced = last_progress(t);
    assert!(advanced > start);
    assert_eq!(visit(t, true, advanced + STALL - TICK), Ok((false, true)));
    assert_eq!((published(t), t.state.output.records()), (general, 2));

    // Repeating it is accepted, and is not progress.
    peer.ack(&mut t.state, &read[0]);
    assert_eq!(last_progress(t), advanced);
    assert_eq!(
        visit(t, true, advanced + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );
    assert_eq!((published(t), t.state.output.records()), (general, 2));
}

/// Unacknowledged records alone never close a connection, and the idle time
/// before the first blocked visit does not count against the reader.
#[test]
fn an_idle_connection_stays_open_until_a_record_has_to_wait() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let _peer = attach_files(t);
    let last = fill_ordinary(t);
    let general = published(t);
    let late = last_progress(t) + 60 * STALL;
    assert_eq!(visit(t, true, late), Ok((false, false)));
    assert_eq!((published(t), t.state.output.records()), (general, 0));

    publish_outputs(t, last + 1);
    assert_eq!(visit(t, true, late), Ok((false, true)));
    assert_eq!(visit(t, true, late + STALL - TICK), Ok((false, true)));
    assert_eq!(
        visit(t, true, late + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );
    assert_eq!((published(t), t.state.output.records()), (general, 1));
}

/// A role visit may be the first to see the blockage. It starts the clock but
/// never judges it.
#[test]
fn a_role_visit_starts_the_clock_that_only_an_owner_visit_judges() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let _peer = attach_files(t);
    let last = fill_ordinary(t);
    let late = last_progress(t) + 60 * STALL;
    publish_outputs(t, last + 1);
    assert_eq!(visit(t, false, late), Ok((false, true)));
    assert_eq!(visit(t, true, late + STALL - TICK), Ok((false, true)));
    assert_eq!(visit(t, false, late + STALL), Ok((false, true)));
    assert_eq!(
        visit(t, true, late + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );
}

/// The owner sleeps until the deadline, and an unblocked wire asks for none.
#[test]
fn only_a_blocked_wire_asks_the_owner_to_wake_at_its_deadline() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = attach_files(t);
    let last = fill_ordinary(t);
    let late = last_progress(t) + 60 * STALL;
    assert_eq!(visit(t, true, late), Ok((false, false)));
    assert_eq!(t.authentication_wait(late), Duration::MAX);

    publish_outputs(t, last + 1);
    assert_eq!(visit(t, true, late), Ok((false, true)));
    assert_eq!(t.authentication_wait(late), STALL);
    assert_eq!(t.authentication_wait(late + STALL - TICK), TICK);
    // A deadline that passed before the visit cannot make the owner spin.
    assert_eq!(t.authentication_wait(late + 2 * STALL), TICK);

    let read = peer.read(&mut t.state, 1);
    peer.ack(&mut t.state, &read[0]);
    assert_eq!(visit(t, true, late + 2 * STALL), Ok((false, false)));
    assert_eq!(t.authentication_wait(late + 2 * STALL), Duration::MAX);
}

/// The wire outlives a closed peer until its last requests are drained. Nothing
/// judges it then, so a kept deadline would wake the owner on every pass.
#[test]
fn a_closed_peer_leaves_no_deadline_behind() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let peer = attach_files(t);
    let last = fill_ordinary(t);
    let start = last_progress(t);
    publish_outputs(t, last + 1);
    assert_eq!(visit(t, true, start), Ok((false, true)));
    drop(peer);
    assert_eq!(visit(t, true, start + STALL), Ok((true, false)));
    assert_eq!(t.authentication_wait(start + STALL), Duration::MAX);
}

/// The two objects that Session publishes again after a refusal.
#[derive(Clone, Copy, Debug)]
enum Retried {
    Indicators,
    Catalog,
}

impl Retried {
    fn attach(self, t: &mut ShellSessionTransport) -> Peer {
        match self {
            Self::Indicators => {
                t.state.capabilities |= SOPHIA_SHELL_CAPABILITY_VIEW_INDICATORS;
                attach_files(t)
            }
            Self::Catalog => {
                t.state.capabilities |= SOPHIA_SHELL_CAPABILITY_APPLICATION_CATALOG;
                Peer::attach(
                    &mut t.state,
                    Some(crate::ContentStoreProfile::NativeLauncher),
                )
            }
        }
    }

    fn publish(self, t: &mut ShellSessionTransport) -> Result<(), ShellTransportError> {
        let transaction = TransactionId::from_raw(700);
        match self {
            Self::Indicators => t.publish_indicators(
                transaction,
                &ShellIndicatorSnapshot {
                    connection_epoch: 1,
                    generation: 1,
                    active_output: None,
                    statuses: vec![],
                    indicators: vec![],
                },
            ),
            Self::Catalog => t.publish_catalog(
                transaction,
                &ShellPersistentCatalog {
                    catalog: ShellApplicationCatalog {
                        connection_epoch: 1,
                        generation: 1,
                        entries: vec![],
                    },
                    identities: Default::default(),
                },
            ),
        }
    }
}

fn blocked_since(t: &mut ShellSessionTransport) -> Option<Instant> {
    t.state.files_mut().unwrap().blocked_since
}

fn a_refused_object_is_judged_with_an_empty_queue(object: Retried) {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let _peer = object.attach(t);
    fill_ordinary(t);
    let general = published(t);
    let full = |result: Result<(), ShellTransportError>| {
        assert_eq!(result, Err(ShellTransportError::ActivationQueueSaturated))
    };
    full(object.publish(t));
    assert_eq!((published(t), t.state.output.records()), (general, 0));
    // The deadline exists before any other visit happens.
    let start = blocked_since(t).expect("the refusal starts the clock");
    assert_eq!(t.authentication_wait(start), STALL);
    assert_eq!(visit(t, true, start + STALL - TICK), Ok((false, false)));

    // Trying again does not move the start.
    full(object.publish(t));
    assert_eq!(visit(t, true, start + STALL - TICK), Ok((false, false)));
    assert_eq!(visit(t, false, start + STALL), Ok((false, false)));
    assert_eq!(
        visit(t, true, start + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );
}

#[test]
fn a_refused_indicator_set_is_judged_with_an_empty_queue() {
    a_refused_object_is_judged_with_an_empty_queue(Retried::Indicators);
}

#[test]
fn a_refused_catalog_is_judged_with_an_empty_queue() {
    a_refused_object_is_judged_with_an_empty_queue(Retried::Catalog);
}

/// Control: once the reader made room, Session's own delay before it publishes
/// is not a stall, and neither is an object already published.
fn a_reader_that_made_room_is_not_judged(object: Retried) {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let mut peer = object.attach(t);
    fill_ordinary(t);
    assert!(object.publish(t).is_err());
    let read = peer.read(&mut t.state, 1);
    peer.ack(&mut t.state, &read[0]);
    let late = last_progress(t) + 60 * STALL;
    assert_eq!(visit(t, true, late), Ok((false, false)));
    assert_eq!(t.authentication_wait(late), Duration::MAX);

    // Publishing takes the only place, so the journal is full again.
    assert_eq!(object.publish(t), Ok(()));
    let late = late + 60 * STALL;
    assert_eq!(visit(t, true, late), Ok((false, false)));
    assert_eq!(visit(t, true, late + 60 * STALL), Ok((false, false)));
}

#[test]
fn a_reader_with_room_for_the_indicator_set_is_not_judged() {
    a_reader_that_made_room_is_not_judged(Retried::Indicators);
}

#[test]
fn a_reader_with_room_for_the_catalog_is_not_judged() {
    a_reader_that_made_room_is_not_judged(Retried::Catalog);
}

/// Control: a set that Session no longer owes is not a stall.
#[test]
fn a_withdrawn_indicator_set_is_not_judged() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let _peer = Retried::Indicators.attach(t);
    fill_ordinary(t);
    assert!(Retried::Indicators.publish(t).is_err());
    let start = blocked_since(t).unwrap();
    t.withdraw_indicators();
    assert_eq!(visit(t, true, start + STALL), Ok((false, false)));
    assert_eq!(t.authentication_wait(start + STALL), Duration::MAX);
}

/// Both paths share one clock: ending one leaves the start of the other.
#[test]
fn withdrawing_the_set_keeps_the_start_of_a_blocked_queue() {
    let mut fixture = Fixture::new(64);
    let t = &mut fixture.transport;
    let _peer = Retried::Indicators.attach(t);
    let last = fill_ordinary(t);
    let late = last_progress(t) + 60 * STALL;
    publish_outputs(t, last + 1);
    assert_eq!(visit(t, true, late), Ok((false, true)));
    assert!(Retried::Indicators.publish(t).is_err());
    assert_eq!(visit(t, true, late + TICK), Ok((false, true)));
    t.withdraw_indicators();
    assert_eq!(visit(t, true, late + STALL - TICK), Ok((false, true)));
    assert_eq!(
        visit(t, true, late + STALL),
        Err(ShellTransportError::ContentQueueSaturated)
    );
}

/// Fills the ordinary part with an allocation already granted, so that only
/// the invalidation or the ordinary record under test comes after it.
fn filled_with_allocation(t: &mut ShellSessionTransport) -> (u64, ContentAllocationId) {
    let grant = t.state.content_grant.unwrap();
    let output = ContentOutputId {
        id: 1,
        generation: 1,
    };
    let allocation = ContentAllocationId {
        id: 1,
        generation: 1,
    };
    let last = fill_ordinary(t);
    let store = t.content_epochs.allocations_mut(grant).unwrap();
    store
        .request(
            TransactionId::from_raw(600),
            ContentAllocationRequest {
                grant,
                output,
                allocation_request_id: 1,
                operation: 1,
                role: 1,
                edge: 1,
                prior: ContentAllocationId::default(),
                parent: ContentAllocationId::default(),
                parent_presentation_epoch: 0,
                anchor_parent_rect: ContentPixelRect::default(),
                desired_width: 100,
                desired_height: 20,
                margins: ContentMargins::default(),
            },
            &[],
            0,
        )
        .unwrap();
    store
        .grant(
            1,
            ContentAllocationSnapshot {
                native_opening: None,
                output,
                allocation,
                scale_generation: 1,
                scale_numerator: 1,
                scale_denominator: 1,
                role: 1,
                edge: 1,
                margins: ContentMargins::default(),
                logical: ContentLogicalRect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 20,
                },
                pixel: ContentPixelRect {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 20,
                },
                parent: ContentAllocationId::default(),
                anchor_parent_rect: ContentPixelRect::default(),
                allowed_reservation_extent: 20,
            },
            &[],
        )
        .unwrap();
    // The peer is not told of the grant, which would use a journal place.
    assert!(store.take_event().is_some());
    assert!(store.take_event().is_none());
    (last, allocation)
}

fn journal_use(t: &mut ShellSessionTransport) -> (usize, usize) {
    let facts = t.state.files_mut().unwrap().export().journal().facts();
    (facts.records, facts.bytes)
}

/// The contract lists allocation invalidation with the unsolicited events that
/// may only use the other 192 places. The code counts it as a control record.
/// From the same full ordinary part, it is published and `Outputs` is not.
#[test]
fn an_allocation_invalidation_uses_the_reserve_where_outputs_must_wait() {
    let mut ordinary = Fixture::new(64);
    let t = &mut ordinary.transport;
    let _ordinary_peer = attach_files(t);
    let (last, _) = filled_with_allocation(t);
    let full = journal_use(t);
    publish_outputs(t, last + 1);
    assert!(!t.state.output.front().unwrap().control);
    assert!(!Peer::drain(&mut t.state));
    assert_eq!((journal_use(t), t.state.output.records()), (full, 1));

    let mut invalidated = Fixture::new(64);
    let t = &mut invalidated.transport;
    let mut peer = attach_files(t);
    let (_, allocation) = filled_with_allocation(t);
    assert_eq!(journal_use(t), full, "both start with the same room");
    t.invalidate_content_allocation(
        TransactionId::from_raw(601),
        allocation,
        ContentReason::AllocationLost,
    )
    .unwrap();
    let queued = t.state.output.front().unwrap();
    assert!(queued.control);
    let (kind, body) = queued.record.native().unwrap();
    let size = SHELL_FILE_HEADER_BYTES + body.len();
    assert_eq!(kind, ShellFileKind::AllocationResult);
    // The class decides, not the size: as an ordinary record it would wait.
    assert!(journal_fits(t, size, true));
    assert!(!journal_fits(t, size, false));
    assert!(Peer::drain(&mut t.state));
    assert_eq!(
        (journal_use(t), t.state.output.records()),
        ((full.0 + 1, full.1 + size), 0)
    );

    let events = peer.read(&mut t.state, full.0 + 1);
    let event = decode_shell_file_allocation_result(&events[full.0]).unwrap();
    assert_eq!(event.transaction.raw(), 601);
    let ShellContentRecord::AllocationResult(result) = event.record else {
        panic!("expected AllocationResult record");
    };
    assert_eq!((result.allocation_request_id, result.status), (0, 4));
    assert_eq!(result.reason, ContentReason::AllocationLost as u16);
    assert_eq!(result.allocation, allocation);
}
