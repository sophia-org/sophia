//! The example panel `sophia-bars-rs` against a scripted Session, as the first
//! guest trial uses it.
use super::*;
use std::cell::RefCell;

#[path = "../../../../examples/sophia-bars-rs/src/bars.rs"]
#[allow(dead_code)]
mod program;

thread_local!(static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });

type Opens = Vec<(TransactionId, ShellFrameStreamKey, u64)>;
thread_local!(static OPENS: RefCell<Opens> = const { RefCell::new(Vec::new()) });

// What the program is told of the time, in ms.
thread_local!(static CLOCK: std::cell::Cell<(Instant, u64)> = std::cell::Cell::new((Instant::now(), 0)));

fn clock() -> Instant {
    let (start, now) = CLOCK.get();
    start + Duration::from_millis(now)
}

fn said() -> Vec<String> {
    LINES.with(|lines| lines.take())
}

struct Held {
    sent: Sent,
    id: u64,
    source: u64,
}

struct Session {
    bars: program::Bars,
    peer: Peer,
    files: Vec<File>,
    held: Vec<Held>,
    allocations: u64,
    /// This source gets its `SP1Q` and no more.
    stuck: Option<u32>,
    waiting: Vec<Offer>,
    /// Scenes get no outcome while this is set.
    slow: bool,
    scenes: Vec<BoundCommit>,
    answers: Vec<ContentActionAck>,
    epoch: u64,
    /// Of output 2.
    scale: u32,
    /// The bindings that were asked for anything, in order.
    asked: Vec<u64>,
    /// Offers get no answer while this is set.
    mute: bool,
    /// Popouts that are asked for wait here while this is set.
    late: Option<Vec<Sent>>,
    /// The first colour of each picture that was offered from source 2.
    drawn: Vec<[u8; 4]>,
}

impl Session {
    fn start(pointer: bool) -> Self {
        let mut session = Self::open(pointer);
        let peer = &mut session.peer;
        serve(peer, "outputs", 0x501, "outputs-5");
        say(peer, "say-outputs-5");
        serve(peer, NODE, 0x902, "bindings-2");
        announcement(peer, OUTPUT_BINDINGS, 5, 0x902);
        session.run();
        assert_eq!(said(), ["r22 ready 1 1 1", "r22 ready 2 2 2"]);
        session
    }

    fn open(pointer: bool) -> Self {
        let (mut connection, mut peer) = if pointer {
            open_pointer()
        } else {
            open_shared()
        };
        peer.hold_pixel_offers = true;
        let (sources, files) = (0..3).map(|_| ExclusivePanel::for_tests().unwrap()).unzip();
        connection.give_pixel_sources(sources).unwrap();
        said();
        let log = |line: &str| LINES.with(|lines| lines.borrow_mut().push(line.into()));
        Self {
            bars: program::Bars::new(connection, log, clock),
            peer,
            files,
            held: vec![],
            allocations: 20,
            stuck: None,
            waiting: vec![],
            slow: false,
            scenes: vec![],
            answers: vec![],
            epoch: 0,
            scale: 1,
            asked: vec![],
            mute: false,
            late: None,
            drawn: vec![],
        }
    }

    /// Both files with the same facts. Output 1 keeps its binding.
    fn outputs(&mut self, facts: u64, listed: bool, b: Option<BindingState>) {
        let file = decode_shell_file_outputs(&shared("outputs-5")).unwrap();
        let ShellContentRecord::OutputFacts(mut value) = file.record else {
            panic!()
        };
        value.facts_generation = facts;
        value.outputs.sort_by_key(|row| row.output.id);
        let output = value.outputs[1].output;
        value.outputs[1].local_width /= self.scale;
        value.outputs[1].local_height /= self.scale;
        value.outputs[1].scale_numerator = self.scale;
        value.outputs[1].scale_generation = self.scale.into();
        value.outputs.truncate(if listed { 2 } else { 1 });
        let mut rows = vec![OutputBinding {
            output: value.outputs[0].output,
            state: Bound {
                generation: 1,
                source: 1,
            },
        }];
        rows.extend(b.map(|state| OutputBinding { output, state }));
        let record = ShellFileTransactionRecord {
            transaction: file.transaction,
            record: ShellContentRecord::OutputFacts(value),
        };
        let header = object_header(ShellFileKind::Outputs, EPOCH);
        let bytes = encode_shell_file_outputs(header, &record).unwrap();
        publish(&mut self.peer, "outputs", 0x500 + facts, bytes, usize::MAX);
        let object = ShellFileKind::Outputs as u16;
        announcement(&mut self.peer, object, facts, 0x500 + facts);
        let value = OutputBindings {
            facts_generation: facts,
            bindings_revision: facts,
            rows,
            ..bindings(facts, facts, 1)
        };
        announce(&mut self.peer, &value, 0x900 + facts);
    }

    /// Steps 4 to 6 of a change to output 2: everything of its binding is ended
    /// and given back. Nothing that it lent or showed is left.
    fn settle(&mut self, reason: u16) {
        let on = |held: &Held| held.sent.0.output.id == 2;
        self.held
            .sort_by_key(|held| std::cmp::Reverse(held.sent.0.role));
        let (ended, kept) = std::mem::take(&mut self.held).into_iter().partition(on);
        self.held = kept;
        self.discover();
        let ended: Vec<Held> = ended;
        for held in &ended {
            result(&mut self.peer, &held.sent, 4, reason, (held.id, 1));
        }
        self.close_stream(ended[0].sent.2);
        for offer in std::mem::take(&mut self.waiting) {
            self.returned(&offer, false);
        }
        let of = |scene: &&BoundCommit| scene.commit.candidate.output.id == 2;
        let scene = self.scenes.iter().rev().find(of).unwrap();
        let shown = scene.commit.candidate.placements.clone();
        for placement in shown.iter().rev() {
            self.released(placement.resource);
        }
    }

    fn close_stream(&mut self, binding_generation: u64) {
        let of = |open: &&(TransactionId, ShellFrameStreamKey, u64)| open.2 == binding_generation;
        let open = OPENS.with(|o| o.borrow().iter().rev().find(of).cloned());
        let (transaction, key, _) = open.unwrap();
        let header = self.header(ShellFileKind::FrameStreamClosed);
        let record = ShellFrameRecord::Closed {
            transaction,
            key,
            reason: 1,
        };
        let event = BoundFrame {
            record,
            binding_generation,
        };
        self.peer.push(frame::encode(header, &event).unwrap());
    }

    fn run(&mut self) {
        for _ in 0..80 {
            assert!(self.bars.step().unwrap());
            self.peer.pump();
            while !self.mute
                && let Some(held) = self.peer.pixel_offers.pop_front()
            {
                let offer = Offer::decode(&held.data).unwrap();
                if self.source(&offer) == 2 {
                    let mut pixel = [0; 4];
                    self.files[1].read_exact_at(&mut pixel, 0).unwrap();
                    self.drawn.push(pixel);
                }
                self.peer.answer_write(held.tag, 128);
                self.pixel(b"SP1Q", &offer, 0);
                if self.stuck == Some(self.source(&offer)) {
                    self.waiting.push(offer);
                } else {
                    self.copied(&offer);
                }
            }
            while let Some(held) = self.peer.submits.pop_front() {
                let (submission, kind) = staged(&self.peer, &held);
                let size = SHELL_FILE_SUBMIT_BYTES as u32;
                self.peer.answer_write(held.tag, size);
                let event = self.peer.submitted(submission, kind);
                self.peer.push(event);
                let record = self.peer.transactions.last().unwrap().clone();
                self.takes(kind, &record);
            }
        }
    }

    fn source(&self, offer: &Offer) -> u32 {
        let held = self.held.iter().find(|held| held.id == offer.allocation.id);
        held.unwrap().source as u32
    }

    fn header(&mut self, kind: ShellFileKind) -> ShellFileHeader {
        ShellFileHeader {
            kind,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: self.peer.take_sequence(),
        }
    }

    fn pixel(&mut self, magic: &[u8; 4], offer: &Offer, reason: u64) {
        let size = offer.width as u64 | (offer.height as u64) << 32;
        let whole = offer.width as u64 * offer.height as u64 * 4;
        let tail = if magic == b"SP1Q" {
            [0, size, whole, 0]
        } else {
            [0, 0, 0, reason]
        };
        let ids = [EPOCH, 3, 3, self.peer.take_sequence(), offer.number];
        let resource = [offer.resource.id, offer.resource.generation];
        let words = ids.into_iter().chain(resource).chain(tail);
        let mut event = [&magic[..], &96_u32.to_le_bytes()].concat();
        event.extend(words.flat_map(u64::to_le_bytes));
        self.peer.push(event);
    }

    /// Checks every pixel of the copy and gives the source back.
    fn copied(&mut self, offer: &Offer) {
        self.returned(offer, true);
    }

    fn returned(&mut self, offer: &Offer, accepted: bool) {
        let whole = offer.width as usize * offer.height as usize * 4;
        let mut pixels = vec![0; whole];
        if accepted {
            let file = &self.files[self.source(offer) as usize - 1];
            file.read_exact_at(&mut pixels, 0).unwrap();
            assert!(pixels.chunks(4).all(|pixel| pixel[3] == 255));
        }
        let status = ContentResourceStatus {
            grant: GRANT,
            resource: offer.resource,
            status: if accepted { 2 } else { 4 },
            reason: if accepted { 0 } else { 11 },
            next_ordinal: 0,
            admitted_bytes: if accepted { whole as u64 } else { 0 },
        };
        let header = self.header(ShellFileKind::ResourceStatus);
        let record = ShellFileTransactionRecord {
            transaction: tx(offer.number),
            record: ShellContentRecord::ResourceStatus(status),
        };
        let event = encode_shell_file_resource_status(header, &record).unwrap();
        self.peer.push(event);
        self.pixel(b"SP1R", offer, if accepted { 0 } else { 11 });
    }

    fn released(&mut self, resource: ContentResourceId) {
        let header = self.header(ShellFileKind::ResourceReleased);
        let record = ShellFileTransactionRecord {
            transaction: tx(900),
            record: ShellContentRecord::ResourceReleased(ContentResourceReleased {
                grant: GRANT,
                resource,
                reason: 0,
            }),
        };
        let event = encode_shell_file_resource_released(header, &record).unwrap();
        self.peer.push(event);
    }

    fn discover(&mut self) {
        let two = self.scale;
        let scale = |held: &Held| if held.source == 2 { two } else { 1 };
        let row = |held: &Held| {
            let (request, _, binding) = &held.sent;
            [
                held.id,
                1,
                request.output.id,
                request.output.generation,
                u64::from(request.desired_width * scale(held)),
                u64::from(request.desired_height * scale(held)),
                *binding,
                held.source | u64::from(request.role) << 32,
            ]
        };
        self.held
            .sort_by_key(|held| (held.source, held.sent.0.role));
        let rows: Vec<_> = self.held.iter().map(row).collect();
        self.peer.discovery = targets([EPOCH, 3, 3], &rows);
    }

    fn takes(&mut self, kind: ShellFileKind, record: &[u8]) {
        match kind {
            ShellFileKind::AllocationRequest => {
                let record = allocation::decode_request(record).unwrap();
                let ShellContentRecord::AllocationRequest(request) = record.value.record else {
                    panic!()
                };
                let sent = (request, record.value.transaction, record.binding_generation);
                self.asked.push(sent.2);
                if let Some(late) = self.late.as_mut().filter(|_| sent.0.role == 2) {
                    return late.push(sent);
                }
                if sent.0.operation == 3 {
                    let at = self.held.iter().position(|held| held.id == sent.0.prior.id);
                    // Refused if the allocation is already over.
                    let status = if at.is_some() { 3 } else { 2 };
                    let id = at.map_or((0, 0), |at| (self.held.remove(at).id, 1));
                    self.discover();
                    let reason = if at.is_some() { 0 } else { 8 };
                    return result(&mut self.peer, &sent, status, reason, id);
                }
                self.allocations += 1;
                let (id, source) = (self.allocations, sent.0.output.id);
                let scale = if source == 2 { self.scale } else { 1 };
                scaled_result(&mut self.peer, &sent, 1, 0, (id, 1), scale);
                self.held.push(Held { sent, id, source });
                self.discover();
            }
            ShellFileKind::FrameStreamOpen => {
                let bound = frame::decode(record, ShellFileClass::Candidate).unwrap();
                let ShellFrameRecord::Open { transaction, key } = bound.record else {
                    panic!()
                };
                let record = ShellFrameRecord::Opened {
                    transaction,
                    key,
                    ttl_millis: 100,
                };
                let header = self.header(ShellFileKind::FrameStreamOpened);
                OPENS.with(|o| {
                    o.borrow_mut()
                        .push((transaction, key, bound.binding_generation))
                });
                let event = BoundFrame { record, ..bound };
                self.peer.push(frame::encode(header, &event).unwrap());
            }
            ShellFileKind::FrameCommit => {
                let commit = frame::decode_commit(&shared_limits(false).base, record).unwrap();
                self.scenes.push(commit);
                if !self.slow {
                    self.outcome(2, 0);
                }
            }
            ShellFileKind::ResourceRetire => {
                let value = decode_shell_file_resource_retire(record).unwrap();
                let ShellContentRecord::ResourceRetire(retire) = value.record else {
                    panic!()
                };
                self.released(retire.resource);
            }
            ShellFileKind::ActionAck => self.answers.push(input::answer_in(record).1),
            kind => panic!("{kind:?}"),
        }
    }

    /// Of the last scene.
    fn outcome(&mut self, kind: u16, reason: u16) {
        let commit = self.scenes.last().unwrap().clone();
        let candidate = &commit.commit.candidate;
        self.epoch += 1;
        let presented = u64::from(kind == 2);
        let record = ShellFrameRecord::Outcome {
            transaction: commit.commit.transaction,
            outcome: ContentCandidateOutcome {
                grant: GRANT,
                candidate_generation: candidate.candidate_generation,
                output: candidate.output,
                kind,
                reason,
                presentation_epoch: self.epoch * presented,
                work_area_generation: 0,
                wm_commit_generation: 0,
            },
            stream_id: candidate.pacing_permit,
            allocation: candidate.surfaces[0].allocation,
            facts_generation: 0,
            credit_expires_msec: 9,
        };
        let header = self.header(ShellFileKind::FrameOutcome);
        let event = BoundFrame {
            record,
            binding_generation: commit.binding_generation,
        };
        self.peer.push(frame::encode(header, &event).unwrap());
        if let Some(retire) = commit.commit.retire.filter(|_| kind == 2) {
            self.released(retire.resource);
        }
    }

    /// A click on a target of the last scene of this output, or a dismissal.
    fn press(&mut self, event_id: u64, output: u64, target: u64) {
        let of = |scene: &&BoundCommit| scene.commit.candidate.output.id == output;
        let scene = self.scenes.iter().rev().find(of).unwrap();
        let surface = if target == 0 { 1 } else { 0 };
        let candidate = &scene.commit.candidate;
        let action = ContentAction {
            grant: GRANT,
            output: candidate.output,
            candidate_generation: candidate.candidate_generation,
            presentation_epoch: self.epoch,
            interaction_generation: 1,
            allocation: candidate.surfaces[surface].allocation,
            target_id: target,
            target_generation: target.min(1),
            action_id: target,
            event_id,
            kind: if target == 0 { 2 } else { 1 },
            reason: 0,
        };
        let header = self.header(ShellFileKind::Action);
        let record = ShellFileTransactionRecord {
            transaction: tx(3),
            record: ShellContentRecord::Action(action),
        };
        let event = encode_shell_file_transaction(header, &record).unwrap();
        self.peer.push(event);
    }

    /// The same bindings under the same facts, with the row of output `first` in
    /// front. The program reads them and sends nothing.
    fn rows_turn(&mut self, revision: u64, first: u64) {
        let row = |held: &Held| OutputBinding {
            output: held.sent.0.output,
            state: Bound {
                generation: held.sent.2,
                source: held.source as u32,
            },
        };
        let mut rows: Vec<_> = self.held.iter().map(row).collect();
        rows.sort_by_key(|row| row.output.id != first);
        assert_eq!(rows.len(), 2);
        let value = OutputBindings {
            rows,
            ..bindings(1, revision, 1)
        };
        let (asked, scenes) = (self.asked.len(), self.scenes.len());
        let (opens, drawn) = (OPENS.with(|o| o.borrow().len()), self.drawn.len());
        let sequence = announce(&mut self.peer, &value, 0x900 + revision);
        self.run();
        let read = (NODE.to_owned(), 0x900 + revision);
        assert_eq!(self.peer.opens.last(), Some(&read));
        assert!(self.peer.acks.iter().any(|ack| ack.sequence >= sequence));
        assert_eq!((self.asked.len(), self.scenes.len()), (asked, scenes));
        assert_eq!(OPENS.with(|o| o.borrow().len()), opens);
        assert_eq!(self.drawn.len(), drawn);
        assert_eq!(said(), [""; 0]);
    }

    /// The output and the number of surfaces of each scene after the first ones.
    fn new_scenes(&self, from: usize) -> Vec<(u64, usize)> {
        let of = |scene: &BoundCommit| {
            let candidate = &scene.commit.candidate;
            (candidate.output.id, candidate.surfaces.len())
        };
        self.scenes[from..].iter().map(of).collect()
    }
}

#[test]
fn the_fixed_trial_runs_to_its_end() {
    for pointer in [false, true] {
        let mut session = Session::start(pointer);
        assert_eq!(session.new_scenes(0), [(1, 1), (2, 1)]);
        let [left, right] = &session.scenes[0].targets[..] else {
            panic!()
        };
        assert_eq!((left.0.bounds_px.x, left.0.bounds_px.width), (0, 960));
        assert_eq!((right.0.bounds_px.x, right.0.bounds_px.width), (960, 960));
        // One click is one repaint of that bar.
        session.press(1, 1, 1);
        session.run();
        assert_eq!(said(), ["r22 action 1 1"]);
        assert_eq!(session.new_scenes(2), [(1, 1)]);
        // Session holds the source of the first bar. The second goes on twice.
        session.stuck = Some(1);
        session.press(2, 1, 1);
        session.run();
        session.press(3, 2, 1);
        session.press(4, 2, 1);
        session.run();
        assert_eq!(session.new_scenes(3), [(2, 1), (2, 1)]);
        assert_eq!(session.answers.len(), 4);
        session.stuck = None;
        let offer = session.waiting.pop().unwrap();
        session.copied(&offer);
        session.run();
        assert_eq!(session.new_scenes(5), [(1, 1)]);
        let lines = ["r22 action 1 1", "r22 action 2 1", "r22 action 2 1"];
        assert_eq!(said(), lines);
        // A popout, and a press outside.
        session.press(5, 1, 2);
        session.run();
        assert_eq!(said(), ["r22 action 1 2", "r22 popout 1"]);
        assert_eq!(session.new_scenes(6), [(1, 2)]);
        let request = &session.held[1].sent.0;
        assert_eq!((request.desired_width, request.desired_height), (200, 120));
        session.press(6, 1, 0);
        session.run();
        assert_eq!(said(), ["r22 dismiss 1"]);
        assert_eq!(session.new_scenes(7), [(1, 1)]);
        assert_eq!(session.held.len(), 2);
        // Nothing is drawn by itself, and the popout opens again.
        session.run();
        assert_eq!(session.new_scenes(8), []);
        session.press(7, 2, 2);
        session.run();
        assert_eq!(said(), ["r22 action 2 2", "r22 popout 2"]);
        assert!(session.answers.iter().all(|answer| answer.disposition == 1));
    }
}

/// Session refuses the repaint, because its scene still shows the popout.
#[test]
fn a_dismissal_crosses_a_repaint() {
    let mut session = Session::start(false);
    session.press(1, 1, 2);
    session.run();
    session.slow = true;
    session.press(2, 1, 1);
    session.run();
    session.press(3, 1, 0);
    let before = session.scenes.len();
    session.outcome(3, 11);
    session.slow = false;
    session.run();
    // The popout goes, and then the one repaint is shown.
    assert_eq!(session.new_scenes(before), [(1, 1), (1, 1)]);
    // A wish during the closing is kept, and Session ends the popout itself.
    session.press(4, 1, 2);
    session.run();
    session.slow = true;
    session.press(5, 1, 0);
    session.run();
    session.press(6, 2, 2);
    session.run();
    let at = session.held.iter().position(|held| held.sent.0.role == 2);
    let popout = session.held.remove(at.unwrap());
    session.slow = false;
    session.outcome(2, 0);
    result(&mut session.peer, &popout.sent, 4, 8, (popout.id, 1));
    session.discover();
    session.run();
    assert_eq!(said().last().unwrap(), "r22 popout 2");
}

#[test]
fn a_scene_that_is_refused_without_a_popout_ends_the_program() {
    let mut session = Session::start(false);
    session.slow = true;
    session.press(1, 1, 1);
    session.run();
    session.outcome(3, 3);
    session.peer.pump();
    let error = (0..80).find_map(|_| {
        session.peer.pump();
        session.bars.step().err()
    });
    let text = error.unwrap().to_string();
    assert_eq!(text, "binding 1: a scene was refused, reason 3");
}

#[test]
fn an_idle_stream_ends_and_the_next_click_opens_another() {
    for popout in [false, true] {
        for reason in [1, 6] {
            OPENS.with(|o| o.borrow_mut().clear());
            let mut session = Session::start(false);
            if popout {
                session.press(1, 1, 2);
                session.run();
            }
            for (transaction, key, binding_generation) in OPENS.with(|o| o.borrow().clone()) {
                let header = session.header(ShellFileKind::FrameStreamClosed);
                let record = ShellFrameRecord::Closed {
                    transaction,
                    key,
                    reason,
                };
                let event = BoundFrame {
                    record,
                    binding_generation,
                };
                session.peer.push(frame::encode(header, &event).unwrap());
            }
            session.run();
            let before = session.scenes.len();
            assert_eq!(OPENS.with(|o| o.borrow().len()), 2);
            session.press(2, 1, if popout { 0 } else { 1 });
            session.run();
            assert_eq!(session.new_scenes(before), [(1, 1)]);
            session.press(3, 2, 1);
            session.run();
            assert_eq!(session.new_scenes(before), [(1, 1), (2, 1)]);
            assert_eq!(OPENS.with(|o| o.borrow().len()), 4);
        }
    }
}

/// Output 2 is lost with its popout, lost again during a loan, and rescaled.
/// Output 1 keeps its allocation and its binding through all of it.
#[test]
fn a_bar_survives_every_change_to_the_other_output() {
    let bound = |generation| {
        Some(Bound {
            generation,
            source: 2,
        })
    };
    let retiring = |generation| {
        Some(BindingState::Retiring {
            generation,
            source: 2,
        })
    };
    for pointer in [false, true] {
        OPENS.with(|o| o.borrow_mut().clear());
        let mut session = Session::open(pointer);
        session.outputs(1, false, None);
        session.run();
        assert_eq!(said(), ["r22 ready 1 1 1"]);
        session.outputs(2, true, bound(2));
        session.run();
        assert_eq!(said(), ["r22 ready 2 2 2"]);
        // Lost with its popout on the screen. Nothing is asked for it.
        session.press(1, 2, 2);
        session.run();
        assert_eq!(said(), ["r22 action 2 2", "r22 popout 2"]);
        session.outputs(3, false, retiring(2));
        session.run();
        session.settle(7);
        session.run();
        session.outputs(4, false, None);
        session.run();
        assert_eq!(session.asked, [1, 2, 2]);
        assert_eq!(session.new_scenes(0), [(1, 1), (2, 1), (2, 2)]);
        // The popout is free for output 1.
        session.press(2, 1, 2);
        session.run();
        session.press(3, 1, 0);
        session.run();
        let lines = ["r22 action 1 2", "r22 popout 1", "r22 dismiss 1"];
        assert_eq!(said(), lines);
        assert_eq!(session.new_scenes(3), [(1, 2), (1, 1)]);
        session.outputs(5, true, bound(3));
        session.run();
        assert_eq!(said(), ["r22 ready 2 3 2"]);
        // Lost while Session holds its source.
        session.stuck = Some(2);
        session.press(4, 2, 1);
        session.run();
        session.press(5, 1, 1);
        session.run();
        assert_eq!(said(), ["r22 action 2 1", "r22 action 1 1"]);
        assert_eq!(session.new_scenes(5), [(2, 1), (1, 1)]);
        assert_eq!(session.waiting.len(), 1);
        session.outputs(6, false, retiring(3));
        session.run();
        session.settle(7);
        session.stuck = None;
        session.run();
        session.outputs(7, false, None);
        session.press(6, 1, 1);
        session.run();
        assert_eq!(said(), ["r22 action 1 1"]);
        assert_eq!(session.new_scenes(7), [(1, 1)]);
        session.outputs(8, true, bound(4));
        session.run();
        assert_eq!(said(), ["r22 ready 2 4 2"]);
        // Only the scale changes.
        session.scale = 2;
        session.outputs(9, true, retiring(4));
        session.run();
        session.settle(8);
        session.run();
        session.outputs(10, true, bound(5));
        session.run();
        assert_eq!(said(), ["r22 ready 2 5 2"]);
        let scene = session.scenes.last().unwrap();
        let sizes = scene.targets.iter().map(|target| target.0.bounds_px);
        assert!(sizes.map(|px| (px.width, px.height)).eq([(960, 48); 2]));
        // The stream of output 1 was idle for too long.
        session.close_stream(1);
        session.press(7, 1, 1);
        session.run();
        assert_eq!(said(), ["r22 action 1 1"]);
        assert_eq!(session.new_scenes(8), [(2, 1), (2, 1), (1, 1)]);
        let of = |scene: &&BoundCommit| scene.binding_generation == 1;
        let mut of_one = session.scenes.iter().filter(of);
        let same = |scene: &BoundCommit| scene.commit.candidate.surfaces[0].allocation.id == 21;
        assert!(of_one.all(same));
        let streams = OPENS.with(|o| o.borrow().iter().map(|open| open.2).collect::<Vec<_>>());
        assert_eq!(streams, [1, 2, 3, 4, 5, 1]);
        assert_eq!(session.held.len(), 2);
    }
}

/// What the client sent before it could know that the output was lost.
#[test]
fn late_work_for_a_lost_output_does_no_harm() {
    const LOST: u64 = 2;
    let bound = |generation| {
        Some(Bound {
            generation,
            source: 2,
        })
    };
    let retiring = Some(BindingState::Retiring {
        generation: LOST,
        source: 2,
    });
    for case in ["stale offer", "painted", "popout"] {
        let mut session = Session::open(false);
        session.outputs(1, true, bound(LOST));
        session.run();
        said();
        match case {
            // The refusal comes before the news.
            "stale offer" => {
                session.mute = true;
                session.press(1, 2, 1);
                session.run();
                let offer = session.peer.pixel_offers.pop_front().unwrap();
                session.peer.answer_error(offer.tag, 116);
                session.mute = false;
                session.run();
            }
            // The picture of output 2 waits for the answer to output 1.
            "painted" => {
                session.mute = true;
                session.press(1, 1, 1);
                session.run();
                session.press(2, 2, 1);
                session.run();
                assert_eq!(session.peer.pixel_offers.len(), 1);
            }
            _ => {
                session.late = Some(vec![]);
                session.press(1, 2, 2);
                session.run();
            }
        }
        session.outputs(2, false, retiring);
        session.run();
        let late = session.late.take();
        session.settle(7);
        session.run();
        session.mute = false;
        session.outputs(3, true, bound(3));
        session.run();
        // The answer comes after the fresh binding was read.
        for mut sent in late.into_iter().flatten() {
            sent.0.anchor_parent_rect = ContentPixelRect::default();
            result(&mut session.peer, &sent, 2, 1, (0, 0));
        }
        session.run();
        assert_eq!(said().last().unwrap(), "r22 ready 2 3 2", "{case}");
        for output in [1, 2] {
            session.press(output * 10, output, 2);
            session.run();
            session.press(output * 10 + 1, output, 0);
            session.run();
        }
        let lines = [1, 2].map(|output| {
            let of = |line: &str| line.replace('#', &output.to_string());
            ["r22 action # 2", "r22 popout #", "r22 dismiss #"].map(of)
        });
        assert_eq!(said(), lines.concat(), "{case}");
    }
}

/// Session has no room for a picture of output 2. Output 1 goes on, and the
/// repaint is offered once more, and then not before the next click.
#[test]
fn a_cancelled_picture_is_offered_again_without_a_loop() {
    let bound = |generation| {
        Some(Bound {
            generation,
            source: 2,
        })
    };
    let retiring = |generation| {
        Some(BindingState::Retiring {
            generation,
            source: 2,
        })
    };
    // B, G, R and 255, from the palette of source 2.
    const TONES: [[u8; 4]; 4] = [
        [0x20, 0x10, 0x40, 255],
        [0x60, 0x20, 0xa0, 255],
        [0xa0, 0x40, 0xe0, 255],
        [0xe0, 0xa0, 0xff, 255],
    ];
    let name = |offer: &Offer| (offer.resource.id, offer.resource.generation);
    let mut session = Session::open(false);
    session.outputs(1, true, bound(2));
    session.run();
    session.stuck = Some(2);
    let click = |session: &mut Session, event_id, output| {
        session.press(event_id, output, 1);
        session.run();
    };
    let cancel = |session: &mut Session| {
        let offer = session.waiting.pop().unwrap();
        session.returned(&offer, false);
        session.run();
        offer
    };
    let drawn = |session: &mut Session, tones: &[usize]| {
        let wanted: Vec<_> = tones.iter().map(|tone| TONES[*tone]).collect();
        assert_eq!(std::mem::take(&mut session.drawn), wanted);
    };
    drawn(&mut session, &[0]);

    click(&mut session, 1, 2);
    click(&mut session, 2, 1);
    assert_eq!(session.new_scenes(2), [(1, 1)]);
    let first = cancel(&mut session);
    drawn(&mut session, &[1, 1]);
    assert_eq!(session.new_scenes(3), []);
    let again = session.waiting.pop().unwrap();
    assert!(again.number > first.number);
    assert_eq!(name(&again), (name(&first).0, name(&first).1 + 1));
    session.copied(&again);
    session.run();
    assert_eq!(session.new_scenes(3), [(2, 1)]);

    // Cancelled twice. The repaint stays owed.
    click(&mut session, 3, 2);
    cancel(&mut session);
    cancel(&mut session);
    click(&mut session, 4, 1);
    assert_eq!(session.new_scenes(4), [(1, 1)]);
    assert!(session.waiting.is_empty());
    drawn(&mut session, &[2, 2]);
    // Each click is one attempt, and no repaint is lost.
    click(&mut session, 5, 2);
    cancel(&mut session);
    drawn(&mut session, &[2]);
    assert!(session.waiting.is_empty());
    session.stuck = None;
    click(&mut session, 6, 2);
    drawn(&mut session, &[2, 3, 0]);
    assert_eq!(session.new_scenes(5), [(2, 1); 3]);

    // The removal follows the cancellation at once. Then the client tries again
    // before it can know of the removal.
    for (late, old, facts) in [(false, 2, 2), (true, 3, 5)] {
        session.stuck = Some(2);
        click(&mut session, old * 10, 2);
        drawn(&mut session, if late { &[0, 1] } else { &[1] });
        let offer = session.waiting.pop().unwrap();
        session.returned(&offer, false);
        if late {
            session.mute = true;
            session.run();
            let offer = session.peer.pixel_offers.pop_front().unwrap();
            session.peer.answer_error(offer.tag, 116);
            session.mute = false;
            session.run();
        }
        session.outputs(facts, false, retiring(old));
        session.settle(7);
        session.run();
        session.outputs(facts + 1, false, None);
        session.run();
        drawn(&mut session, &[]);
        assert!(session.peer.pixel_offers.is_empty());
        session.stuck = None;
        said();
        session.outputs(facts + 2, true, bound(old + 1));
        session.run();
        assert_eq!(said(), [format!("r22 ready 2 {} 2", old + 1)]);
        click(&mut session, old * 10 + 1, 1);
        assert_eq!(said(), ["r22 action 1 1"]);
    }
    drawn(&mut session, &[0]);
}

/// The lock comes between a commit that Session accepted and its flip. Nothing
/// tells the client when the cover goes, so it waits for a click on that bar.
#[test]
fn a_cancelled_scene_waits_for_a_click() {
    for pointer in [false, true] {
        let mut session = Session::start(pointer);
        session.drawn.clear();
        let click = |session: &mut Session, event_id, output| {
            session.press(event_id, output, 1);
            session.run();
        };
        // Session goes on showing the scene before it, and takes its clicks.
        let cancelled = |session: &mut Session, event_id| {
            let shown = session.scenes.len();
            session.slow = true;
            click(session, event_id, 2);
            assert_eq!(session.scenes.len(), shown + 1);
            session.outcome(3, 11);
            session.slow = false;
            let scene = session.scenes.pop().unwrap();
            session.run();
            session.run();
            assert_eq!(session.scenes.len(), shown, "no commit by itself");
            let commit = scene.commit;
            let old = commit.retire.map(|retire| retire.resource);
            (commit.candidate.placements[0].resource, old)
        };
        let owed = cancelled(&mut session, 1);
        let shown = session.scenes.len();
        click(&mut session, 2, 1);
        assert_eq!(session.new_scenes(shown), [(1, 1)]);
        // The same picture, which Session has already.
        assert_eq!(cancelled(&mut session, 3), owed);
        assert_eq!(session.drawn.len(), 1);

        click(&mut session, 4, 2);
        assert_eq!(session.new_scenes(shown + 1), [(2, 1); 3]);
        let first = &session.scenes[shown + 1].commit;
        let old = first.retire.map(|retire| retire.resource);
        assert_eq!((first.candidate.placements[0].resource, old), owed);
        // B, G, R and 255 of the tones 1, 2 and 3.
        let tones = [
            [0x60, 0x20, 0xa0, 255],
            [0xa0, 0x40, 0xe0, 255],
            [0xe0, 0xa0, 0xff, 255],
        ];
        assert_eq!(std::mem::take(&mut session.drawn), tones);

        let (unused, _) = cancelled(&mut session, 5);
        said();
        let (generation, source) = (2, 2);
        session.outputs(
            6,
            false,
            Some(BindingState::Retiring { generation, source }),
        );
        session.settle(7);
        // Session retires every accepted picture of the binding itself.
        session.released(unused);
        session.run();
        session.outputs(7, false, None);
        session.run();
        session.drawn.clear();
        session.outputs(
            8,
            true,
            Some(Bound {
                generation: 3,
                source,
            }),
        );
        session.run();
        assert_eq!(said(), ["r22 ready 2 3 2"]);
        assert_eq!(session.drawn, [[0x20, 0x10, 0x40, 255]]);
    }
}

/// The lock comes while the popout is open. Each attempt to take it away is
/// cancelled until the cover goes, and nothing tells the client when.
#[test]
fn a_cancelled_removal_of_the_popout_is_tried_again_after_a_second() {
    for pointer in [false, true] {
        let mut session = Session::start(pointer);
        let at = |now| CLOCK.set((CLOCK.get().0, now));
        let due = |session: &Session| session.bars.wait().as_millis();
        at(0);
        session.press(1, 2, 2);
        session.run();
        session.drawn.clear();
        session.slow = true;
        let cancelled = |session: &mut Session| {
            let shown = session.scenes.len();
            session.run();
            assert_eq!(session.new_scenes(shown), [(2, 1)]);
            session.outcome(3, 11);
            session.scenes.pop();
            session.run();
            assert_eq!(session.scenes.len(), shown, "no second one");
        };
        session.press(2, 2, 0);
        cancelled(&mut session);
        assert_eq!(due(&session), 1000);

        // The other bar goes on.
        at(999);
        let shown = session.scenes.len();
        session.press(3, 1, 1);
        session.run();
        assert_eq!(session.new_scenes(shown), [(1, 1)]);
        session.outcome(2, 0);
        session.run();
        assert_eq!(session.scenes.len(), shown + 1);
        assert_eq!(due(&session), 1);
        at(1000);
        cancelled(&mut session);

        // One click brings an attempt forward, and the next does not.
        at(1500);
        session.press(4, 2, 1);
        cancelled(&mut session);
        for now in [1600, 2499] {
            at(now);
            if now == 1600 {
                session.press(5, 2, 1);
            }
            session.run();
            assert_eq!(session.scenes.len(), shown + 1);
            assert_eq!(due(&session), u128::from(2500 - now));
        }

        // The cover is gone. The repaints that are owed come after the popout.
        assert_eq!(session.held.len(), 3);
        session.slow = false;
        at(2500);
        session.run();
        assert_eq!(session.new_scenes(shown + 1), [(2, 1); 3]);
        let tones = [[0x60, 0x20, 0xa0, 255], [0xa0, 0x40, 0xe0, 255]];
        assert_eq!(session.drawn, tones);
        assert_eq!(session.held.len(), 2);
        assert_eq!(session.answers.len(), 5);
        assert_eq!(due(&session), 1000);
    }
}

/// Output 2 is listed before output 1, and then after it again. Session itself
/// sorts its rows, so only this test sends them so.
#[test]
fn rows_that_change_places_change_nothing_else() {
    for pointer in [false, true] {
        OPENS.with(|o| o.borrow_mut().clear());
        let mut session = Session::open(pointer);
        let second = Bound {
            generation: 2,
            source: 2,
        };
        session.outputs(1, true, Some(second));
        session.run();
        assert_eq!(said(), ["r22 ready 1 1 1", "r22 ready 2 2 2"]);
        let bars = |session: &Session| {
            let of = |held: &Held| (held.id, held.source, held.sent.2);
            session.held.iter().map(of).collect::<Vec<_>>()
        };
        let first = bars(&session);
        // A click on one bar shows its next picture, and the other stays as it is.
        let only = |session: &mut Session, event_id, output| {
            let shown = session.scenes.len();
            session.press(event_id, output, 1);
            session.run();
            assert_eq!(said(), [format!("r22 action {output} 1")]);
            assert_eq!(session.new_scenes(shown), [(output, 1)]);
        };
        // The file comes while Session holds a picture of output 2.
        session.stuck = Some(2);
        session.press(1, 2, 1);
        session.run();
        assert_eq!(said(), ["r22 action 2 1"]);
        session.rows_turn(2, 2);
        only(&mut session, 2, 1);
        session.stuck = None;
        let offer = session.waiting.pop().unwrap();
        session.copied(&offer);
        session.run();
        assert_eq!(session.new_scenes(2), [(1, 1), (2, 1)]);
        only(&mut session, 3, 2);
        only(&mut session, 4, 1);
        session.press(5, 2, 2);
        session.run();
        session.press(6, 2, 0);
        session.run();
        let lines = ["r22 action 2 2", "r22 popout 2", "r22 dismiss 2"];
        assert_eq!(said(), lines);
        assert_eq!(session.new_scenes(6), [(2, 2), (2, 1)]);
        session.rows_turn(3, 1);
        only(&mut session, 7, 1);
        only(&mut session, 8, 2);
        assert_eq!(bars(&session), first);
        // B, G, R and 255 of the tones 0 to 2, the popout and tone 3.
        let tones = [
            [0x20, 0x10, 0x40, 255],
            [0x60, 0x20, 0xa0, 255],
            [0xa0, 0x40, 0xe0, 255],
            [0x20, 0x10, 0x40, 255],
            [0xe0, 0xa0, 0xff, 255],
        ];
        assert_eq!(session.drawn, tones);
        assert_eq!(session.answers.len(), 8);
        let streams = OPENS.with(|o| o.borrow().iter().map(|open| open.2).collect::<Vec<_>>());
        assert_eq!(streams, [1, 2]);
    }
}
