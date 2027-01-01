//! Lent pictures on screen: a frame stream for each binding. The C SDK runs the
//! same sequences.
use super::*;
use sophia_shell_client::{Change, Scene};
use sophia_shell_protocol::shell_r22::frame::{self, BoundCommit, BoundFrame};

/// A stream as Session knows it.
#[derive(Clone, Copy)]
struct Stream {
    transaction: TransactionId,
    key: ShellFrameStreamKey,
    binding: u64,
}

fn scene(binding_generation: u64, change: Change) -> Scene {
    Scene {
        binding_generation,
        change,
        reservation_extent: 0,
        targets: vec![],
    }
}

const BUSY: ShellClientError = ShellClientError::QueueSaturated;
const NO: ShellClientError = ShellClientError::InvalidArgument("frame request not allowed now");

impl Desk {
    fn taken(&mut self, ticket: Ticket) -> Vec<u8> {
        let record = commit(&mut self.connection, &mut self.peer, ticket);
        self.pass();
        record
    }

    fn say(&mut self, kind: ShellFileKind, record: ShellFrameRecord, binding_generation: u64) {
        let header = ShellFileHeader {
            kind,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: self.peer.take_sequence(),
        };
        let event = match record {
            ShellFrameRecord::Refused { .. } => {
                encode_shell_frame_record(header, &record, SHELL_FRAME_REVISION)
            }
            record => frame::encode(
                header,
                &BoundFrame {
                    record,
                    binding_generation,
                },
            ),
        };
        self.peer.push(event.unwrap());
        self.pass();
    }

    fn opened(&mut self, binding: u64) -> Stream {
        let ticket = self.connection.open_stream(binding).unwrap();
        let record = frame::decode(&self.taken(ticket), ShellFileClass::Candidate).unwrap();
        let ShellFrameRecord::Open { transaction, key } = record.record else {
            panic!()
        };
        assert_eq!(record.binding_generation, binding);
        let opened = ShellFrameRecord::Opened {
            transaction,
            key,
            ttl_millis: 100,
        };
        self.say(ShellFileKind::FrameStreamOpened, opened, binding);
        Stream {
            transaction,
            key,
            binding,
        }
    }

    fn committed(&mut self, binding: u64, change: Change) -> BoundCommit {
        let ticket = self
            .connection
            .commit_scene(&scene(binding, change))
            .unwrap();
        let bytes = self.taken(ticket);
        let base = ContentLimits::prototype(GRANT);
        let limits = shell_r20::Limits {
            base,
            hover_granted: false,
            press_granted: false,
            drag_granted: false,
            drag_axis_steps: 0,
            drag_max_rate_millihz: 0,
            max_overlays: 0,
            max_overlay_extent_px: 0,
            max_overlay_bytes: 0,
            overlay_lifetime_ms: 0,
        };
        frame::decode_commit(&limits, &bytes).unwrap()
    }

    /// `kind` 2 is presented, with new credit.
    fn outcome(&mut self, stream: &Stream, commit: &BoundCommit, kind: u16) {
        let presented = u64::from(kind == 2);
        let record = ShellFrameRecord::Outcome {
            transaction: commit.commit.transaction,
            outcome: ContentCandidateOutcome {
                grant: GRANT,
                candidate_generation: commit.commit.candidate.candidate_generation,
                output: stream.key.output,
                kind,
                reason: if kind == 2 { 0 } else { 8 },
                presentation_epoch: 5 * presented,
                work_area_generation: 0,
                wm_commit_generation: 0,
            },
            stream_id: stream.key.stream_id,
            allocation: stream.key.allocation,
            facts_generation: 0,
            credit_expires_msec: 9 * presented,
        };
        self.say(ShellFileKind::FrameOutcome, record, stream.binding);
    }

    fn refused(&mut self, stream: &Stream, commit: &BoundCommit) {
        let record = ShellFrameRecord::Refused {
            transaction: commit.commit.transaction,
            grant: GRANT,
            output: stream.key.output,
            stream_id: stream.key.stream_id,
            candidate_generation: commit.commit.candidate.candidate_generation,
            request_kind: ShellFileKind::FrameCommit,
            reason: 1,
        };
        self.say(ShellFileKind::FrameRefused, record, 0);
    }

    fn closed(&mut self, stream: &Stream) {
        let record = ShellFrameRecord::Closed {
            transaction: stream.transaction,
            key: ShellFrameStreamKey {
                facts_generation: 0,
                ..stream.key
            },
            reason: 1,
        };
        self.say(ShellFileKind::FrameStreamClosed, record, stream.binding);
    }

    /// A new accepted picture of this allocation.
    fn picture(&mut self, allocation: u64) -> Offer {
        let offer = self.lend(allocation, 1).offer;
        self.copy(&offer);
        assert!(matches!(self.ended(), Some((_, _, LoanEnd::Accepted))));
        offer
    }

    fn try_commit(&mut self, binding: u64, change: Change) -> Result<(), ShellClientError> {
        let commit = self.connection.commit_scene(&scene(binding, change));
        commit.map(|_| ())
    }
}

fn shown(commit: &BoundCommit) -> Vec<u64> {
    let places = commit.commit.candidate.placements.iter();
    places.map(|place| place.resource.id).collect()
}

fn retired(commit: &BoundCommit) -> Option<u64> {
    commit.commit.retire.map(|retire| retire.resource.id)
}

#[test]
fn each_binding_has_its_own_credit() {
    let mut desk = Desk::new(false);
    let (one, two) = (desk.opened(1), desk.opened(2));
    assert_eq!((one.key.stream_id, two.key.stream_id), (1, 2));
    assert_eq!(desk.try_commit(1, Change::Bar), Err(NO));
    let (first, second) = (desk.picture(21), desk.picture(22));
    let left = desk.committed(1, Change::Bar);
    let right = desk.committed(2, Change::Bar);
    assert_eq!(
        (shown(&left), retired(&left)),
        (vec![first.resource.id], None)
    );
    assert_eq!(desk.try_commit(1, Change::Nothing), Err(NO));
    // The second is done first, and goes on.
    desk.outcome(&two, &right, 2);
    let newer = desk.picture(22);
    let right = desk.committed(2, Change::Bar);
    assert_eq!(shown(&right), [newer.resource.id]);
    assert_eq!(retired(&right), Some(second.resource.id));
    assert_eq!(desk.try_commit(1, Change::Nothing), Err(NO));
    desk.outcome(&one, &left, 2);
    desk.outcome(&two, &right, 2);
    // The name that was replaced is free once Session has returned it.
    desk.released(&second);
    let again = desk.picture(22);
    assert_eq!(again.resource.id, second.resource.id);
    assert_eq!(again.resource.generation, 2);
    // Every event was delivered, in order.
    let mut kinds = Vec::new();
    while let Some(record) = desk.connection.take_frame().unwrap() {
        kinds.push(record.kind() as u16);
    }
    assert_eq!(kinds.len(), 5);
    let same = desk.committed(1, Change::Nothing);
    assert_eq!(
        (shown(&same), retired(&same)),
        (vec![first.resource.id], None)
    );
}

#[test]
fn a_popout_comes_and_goes_one_picture_at_a_time() {
    let mut desk = Desk::new(true);
    let stream = desk.opened(1);
    let popout = desk.picture(23);
    // The first commit is the bar alone.
    assert_eq!(desk.try_commit(1, Change::Popout), Err(NO));
    let bar = desk.picture(21);
    let commit = desk.committed(1, Change::Bar);
    desk.outcome(&stream, &commit, 2);
    let commit = desk.committed(1, Change::Popout);
    assert_eq!(shown(&commit), [bar.resource.id, popout.resource.id]);
    let surface = &commit.commit.candidate.surfaces[1];
    assert_eq!((surface.role, surface.anchor_parent_rect.width), (2, 48));
    // The popout ends with its commit still in flight.
    let end = desk.ask(73, Want::Release(23));
    desk.result(&end, 3, 0, (23, 1));
    let change = want(74, Want::Change(21));
    assert_eq!(desk.connection.ask_for_allocation(&change), Err(NOT_NOW));
    desk.outcome(&stream, &commit, 2);
    // Its picture stays until the commit without it.
    for change in [Change::Nothing, Change::Popout] {
        assert_eq!(desk.try_commit(1, change), Err(NO));
    }
    let change = desk
        .connection
        .ask_for_allocation(&want(74, Want::Change(21)));
    assert_eq!(change, Err(NOT_NOW));
    assert_eq!(desk.connection.retire_picture(popout.resource.id), Err(NO));
    let commit = desk.committed(1, Change::PopoutLeaves);
    assert_eq!(shown(&commit), [bar.resource.id]);
    assert_eq!(retired(&commit), Some(popout.resource.id));
    desk.outcome(&stream, &commit, 2);
    let next = desk
        .connection
        .ask_for_allocation(&want(74, Want::Popout(21)));
    assert_eq!(next, Err(NOT_NOW));
    desk.released(&popout);
    desk.ask(74, Want::Popout(21));
}

/// Session may return a picture that is shown or on its way.
#[test]
fn a_picture_that_was_returned_is_not_shown() {
    let mut desk = Desk::new(true);
    let stream = desk.opened(1);
    let (bar, popout) = (desk.picture(21), desk.picture(23));
    let commit = desk.committed(1, Change::Bar);
    desk.released(&bar);
    desk.outcome(&stream, &commit, 2);
    desk.picture(21);
    let commit = desk.committed(1, Change::Bar);
    assert_eq!(retired(&commit), None);
    desk.outcome(&stream, &commit, 2);
    let commit = desk.committed(1, Change::Popout);
    desk.outcome(&stream, &commit, 2);
    desk.released(&popout);
    assert_eq!(desk.try_commit(1, Change::PopoutLeaves), Err(NO));
}

/// The bar's picture comes back while the popout's is replaced. The old one of
/// the popout is retired all the same.
#[test]
fn a_replaced_picture_is_retired_whatever_else_comes_back() {
    let mut desk = Desk::new(true);
    let stream = desk.opened(1);
    let (bar, popout) = (desk.picture(21), desk.picture(23));
    for change in [Change::Bar, Change::Popout] {
        let commit = desk.committed(1, change);
        desk.outcome(&stream, &commit, 2);
    }
    desk.picture(23);
    let commit = desk.committed(1, Change::Popout);
    assert_eq!(retired(&commit), Some(popout.resource.id));
    desk.released(&bar);
    desk.outcome(&stream, &commit, 2);
    let again = desk.connection.retire_picture(popout.resource.id);
    assert_eq!(again, Err(NO));
}

/// A binding retires with a commit in flight. The other one does not notice.
#[test]
fn a_binding_that_retires_ends_only_its_own_stream() {
    let mut desk = Desk::new(false);
    let (one, two) = (desk.opened(1), desk.opened(2));
    let (left, right) = (desk.picture(21), desk.picture(22));
    let commit = desk.committed(1, Change::Bar);
    let other = desk.committed(2, Change::Bar);
    desk.refused(&one, &commit);
    desk.closed(&one);
    desk.released(&left);
    assert_eq!(desk.try_commit(1, Change::Bar), Err(NO));
    desk.outcome(&two, &other, 2);
    let newer = desk.picture(22);
    let commit = desk.committed(2, Change::Bar);
    assert_eq!(shown(&commit), [newer.resource.id]);
    assert_eq!(retired(&commit), Some(right.resource.id));
}

#[test]
fn a_refused_submit_gives_back_what_it_took() {
    let mut desk = Desk::new(false);
    let refuse = |desk: &mut Desk, ticket| {
        let held = submit(&mut desk.connection, &mut desk.peer);
        desk.peer.answer_error(held.tag, EINVAL);
        let settled = settle(&mut desk.connection, &mut desk.peer, ticket);
        assert_eq!(settled, (Custody::Refused(EINVAL), None));
    };
    let ticket = desk.connection.open_stream(1).unwrap();
    refuse(&mut desk, ticket);
    let stream = desk.opened(1);
    // The number of the first one is spent.
    assert_eq!(stream.key.stream_id, 2);
    let picture = desk.picture(21);
    let ticket = desk
        .connection
        .commit_scene(&scene(1, Change::Bar))
        .unwrap();
    refuse(&mut desk, ticket);
    let ticket = desk.connection.retire_picture(picture.resource.id).unwrap();
    assert_eq!(desk.try_commit(1, Change::Bar), Err(BUSY));
    refuse(&mut desk, ticket);
    let commit = desk.committed(1, Change::Bar);
    assert_eq!(commit.commit.candidate.candidate_generation, 2);
    desk.outcome(&stream, &commit, 2);
}

/// The calls of older revisions know nothing of the bindings.
#[test]
fn a_frame_record_from_an_older_call_is_not_sent() {
    let mut desk = Desk::new(false);
    let stream = desk.opened(1);
    let record = ShellFrameRecord::Open {
        transaction: tx(9),
        key: ShellFrameStreamKey {
            stream_id: 9,
            ..stream.key
        },
    };
    let sent = desk.peer.transactions.len();
    let refused = desk.connection.enqueue_frame(&record).unwrap_err();
    assert_eq!(refused, ShellClientError::UnsupportedOnWire);
    desk.pass();
    assert_eq!(desk.peer.transactions.len(), sent);
}

/// Only a close and a retire may wait behind another submission.
#[test]
fn a_close_waits_and_a_commit_does_not() {
    let mut desk = Desk::new(false);
    let stream = desk.opened(1);
    let (older, _) = (desk.picture(21), desk.picture(21));
    let first = desk
        .connection
        .commit_scene(&scene(1, Change::Bar))
        .unwrap();
    assert_eq!(desk.connection.open_stream(2), Err(BUSY));
    let retire = desk.connection.retire_picture(older.resource.id).unwrap();
    let last = desk.connection.close_stream(1).unwrap();
    assert_eq!(desk.connection.close_stream(1), Err(NO));
    desk.taken(first);
    desk.taken(retire);
    let close = frame::decode(&desk.taken(last), ShellFileClass::Candidate).unwrap();
    assert!(matches!(close.record, ShellFrameRecord::Close { key, .. }
        if key.stream_id == stream.key.stream_id));
    assert_eq!(desk.try_commit(1, Change::Nothing), Err(NO));
    // Values that nothing makes valid are told apart.
    desk.opened(2);
    desk.picture(22);
    let mut wide = scene(2, Change::Bar);
    wide.reservation_extent = 1;
    let refused = desk.connection.commit_scene(&wide).unwrap_err();
    assert!(!matches!(refused, ShellClientError::InvalidArgument(_)));
    assert_ne!(refused, BUSY);
    desk.committed(2, Change::Bar);
}

#[test]
fn a_frame_event_that_answers_nothing_ends_the_connection() {
    for wrong in ["an outcome twice", "another binding", "never opened"] {
        let mut desk = Desk::new(false);
        let mut stream = desk.opened(1);
        desk.picture(21);
        let commit = desk.committed(1, Change::Bar);
        let peer = &mut desk.peer;
        let sequence = peer.next_sequence();
        match wrong {
            "an outcome twice" => desk.outcome(&stream, &commit, 2),
            "another binding" => stream.binding = 2,
            _ => stream.key.stream_id = 2,
        }
        assert!(desk.peer.next_sequence() >= sequence);
        let record = ShellFrameRecord::Outcome {
            transaction: commit.commit.transaction,
            outcome: ContentCandidateOutcome {
                grant: GRANT,
                candidate_generation: 1,
                output: stream.key.output,
                kind: 2,
                reason: 0,
                presentation_epoch: 5,
                work_area_generation: 0,
                wm_commit_generation: 0,
            },
            stream_id: stream.key.stream_id,
            allocation: stream.key.allocation,
            facts_generation: 0,
            credit_expires_msec: 9,
        };
        let header = ShellFileHeader {
            kind: ShellFileKind::FrameOutcome,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: desk.peer.take_sequence(),
        };
        let bound = BoundFrame {
            record,
            binding_generation: stream.binding,
        };
        desk.peer.push(frame::encode(header, &bound).unwrap());
        fail(&mut desk.connection, &mut desk.peer);
    }
}

#[path = "file_wire_input.rs"]
mod input;

#[path = "file_wire_bars.rs"]
mod bars;
