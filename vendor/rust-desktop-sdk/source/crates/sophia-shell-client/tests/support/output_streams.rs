//! The tables of frame streams and of input that the C SDK runs as well. Their
//! bytes come from the layouts and their states from a model that is neither SDK.
use super::*;
use crate::files::pointer::{PointerInput, answer, decode_input};
use sophia_shell_protocol::shell_r20::pointer::PointerState;
use sophia_shell_protocol::shell_r22::{
    allocation,
    client::{Ask, File, Pin, Want},
    input,
    loans::{Progress, Written},
};
use sophia_shell_protocol::*;

const TABLE: &str =
    include_str!("../../../sophia-shell-protocol/tests/fixtures/shell_r22_streams.tsv");
const INPUT: &str =
    include_str!("../../../sophia-shell-protocol/tests/fixtures/shell_r22_input.tsv");
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 42,
};

struct Trial {
    client: Client,
    loans: Loans,
    streams: Streams,
    pointer: PointerState,
    limits: shell_r20::Limits,
    sequence: u64,
    ended: bool,
}

fn header(kind: ShellFileKind) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: GRANT.connection_epoch,
        submission_id: 1,
        sequence: 0,
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    let digits = hex.trim_start_matches('-').as_bytes().chunks(2);
    let byte = |pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    digits.map(byte).collect()
}

fn resource(text: &str) -> ContentResourceId {
    let (id, generation) = text.split_once('.').unwrap();
    ContentResourceId {
        id: id.parse().unwrap(),
        generation: generation.parse().unwrap(),
    }
}

impl Trial {
    fn new(n: &[i64]) -> Self {
        let mut base = ContentLimits::prototype(GRANT);
        base.max_allocations_total = 16;
        base.max_allocations_per_output = 4;
        base.max_pending_allocation_requests = 4;
        (base.max_width_px, base.max_height_px) = (8192, 4096);
        base.max_resource_bytes = 4 << 20;
        base.max_popout_extent_px = 1024;
        base.max_margin_logical = 512;
        base.max_popouts_per_output = 1;
        (base.max_resource_ids, base.max_live_resources) = (64, 64);
        base.max_candidate_bytes = n[0] as _;
        base.max_candidate_surfaces = n[1] as _;
        base.max_candidate_placements = 32;
        base.max_candidate_targets = n[2] as _;
        let granted = |at| n.get(at) == Some(&1);
        if let Some(most) = n.get(6) {
            base.max_pending_actions = *most as _;
        }
        let limits = Limits {
            base: shell_r20::Limits {
                base,
                hover_granted: granted(3),
                press_granted: granted(4),
                drag_granted: granted(5),
                drag_axis_steps: if granted(5) { 64 } else { 0 },
                drag_max_rate_millihz: 0,
                max_overlays: 0,
                max_overlay_extent_px: 0,
                max_overlay_bytes: 0,
                overlay_lifetime_ms: 0,
            },
            max_bar_sources: 2,
        };
        Self {
            client: Client::new(&limits, 42).unwrap(),
            loans: Loans::new(&limits, 42).unwrap(),
            streams: Streams::new(&limits),
            pointer: PointerState::new(&limits.base),
            limits: limits.base,
            sequence: 0,
            ended: false,
        }
    }

    fn ask(&mut self, n: &[i64]) -> Result<Vec<u8>, NotAsked> {
        let ask = Ask {
            transaction: TransactionId::from_raw(n[0] as u64),
            want: match (n[1], n[2]) {
                (1, 1) => Want::Bar(n[4] as u64),
                (1, 2) => Want::Popout(n[6] as u64),
                (2, _) => Want::Change(n[5] as u64),
                _ => Want::Release(n[5] as u64),
            },
            edge: n[3] as u16,
            parent_presentation_epoch: n[7] as u64,
            anchor: ContentPixelRect {
                x: n[8] as i32,
                y: n[9] as i32,
                width: n[10] as u32,
                height: n[11] as u32,
            },
            width: n[12] as u32,
            height: n[13] as u32,
            margins: ContentMargins {
                top: n[14] as i16,
                right: n[15] as i16,
                bottom: n[16] as i16,
                left: n[17] as i16,
            },
        };
        let draft = self.client.draft(&ask)?;
        self.client.asked(&draft);
        Ok(allocation::encode_request(header(ShellFileKind::AllocationRequest), &draft).unwrap())
    }

    fn commit(&mut self, n: &[i64]) -> Result<Vec<u8>, NotAsked> {
        let target = |(at, surface): (usize, &i64)| {
            let id = at as u64 + 1;
            let target = ContentTarget {
                surface_index: *surface as u16,
                action_kind: 1,
                target_id: id,
                target_generation: 1,
                action_id: id,
                bounds_px: ContentPixelRect {
                    x: 10 * at as i32,
                    y: 0,
                    width: 10,
                    height: 10,
                },
            };
            (target, 0)
        };
        let change = match n[1] {
            0 => Change::Nothing,
            1 => Change::Bar,
            2 => Change::Popout,
            3 => Change::PopoutLeaves,
            // `Change` has no such value.
            _ => return Err(NotAsked::Malformed(ShellFilePayloadError::Value)),
        };
        let scene = Scene {
            binding_generation: n[0] as u64,
            change,
            reservation_extent: n[2] as u32,
            targets: n[3..].iter().enumerate().map(target).collect(),
        };
        let head = header(ShellFileKind::FrameCommit);
        self.streams.commit(head, &self.client, &self.loans, &scene)
    }

    /// An `ActionAck`, or a `PointerAck` without arguments.
    fn acknowledge(&mut self, n: &[i64]) -> Result<Vec<u8>, NotAsked> {
        let transaction = self.streams.next_transaction().unwrap();
        let sent = if let [event, disposition] = *n {
            if !(1..=2).contains(&disposition) {
                return Err(NotAsked::Malformed(ShellFilePayloadError::Value));
            }
            let held = self.pointer.answer(event as u64).ok_or(NOT_NOW)?;
            let record = ShellFileTransactionRecord {
                transaction,
                record: answer(held, disposition as u16),
            };
            encode_shell_file_transaction(header(ShellFileKind::ActionAck), &record).unwrap()
        } else {
            let ack = self.pointer.ack(transaction, 1).ok_or(NOT_NOW)?;
            ack.encode().unwrap()
        };
        self.streams.transaction_sent(transaction);
        Ok(sent)
    }

    fn loan(&mut self, event: &[u8]) -> Progress {
        self.loans.event(event, self.sequence).unwrap()
    }

    /// Lends one image of this allocation until Session has copied it.
    fn picture(&mut self, allocation: u64) -> String {
        let record = self.client.record().unwrap();
        let mut rows = record.discovery().targets.iter();
        let at = rows
            .position(|row| row.allocation.id == allocation)
            .unwrap();
        let resource = self.loans.name(record, at).unwrap();
        let offer = self.loans.start(record, at, resource).unwrap();
        self.loans.written(offer.number, Written::Taken).unwrap();
        let size = offer.width as u64 | (offer.height as u64) << 32;
        let whole = offer.width as u64 * offer.height as u64 * 4;
        for (magic, tail) in [(b"SP1Q", [0, size, whole, 0]), (b"SP1R", [0; 4])] {
            self.sequence += 1;
            let ids = [41, 42, 42, self.sequence, offer.number];
            let words = ids
                .into_iter()
                .chain([resource.id, resource.generation])
                .chain(tail);
            let mut event = [&magic[..], &96u32.to_le_bytes()].concat();
            event.extend(words.flat_map(u64::to_le_bytes));
            self.loan(&event);
            if magic == b"SP1Q" {
                self.sequence += 1;
                let status = ContentResourceStatus {
                    grant: GRANT,
                    resource,
                    status: 2,
                    reason: 0,
                    next_ordinal: 0,
                    admitted_bytes: whole as _,
                };
                let record = ShellFileTransactionRecord {
                    transaction: TransactionId::from_raw(offer.number),
                    record: ShellContentRecord::ResourceStatus(status),
                };
                let head = self.event_header(ShellFileKind::ResourceStatus);
                let event = encode_shell_file_resource_status(head, &record).unwrap();
                self.loan(&event);
            }
        }
        format!("{}.{}", resource.id, resource.generation)
    }

    fn event_header(&self, kind: ShellFileKind) -> ShellFileHeader {
        ShellFileHeader {
            submission_id: 0,
            sequence: self.sequence,
            ..header(kind)
        }
    }

    fn returned(&mut self, resource: ContentResourceId) {
        self.sequence += 1;
        let released = ContentResourceReleased {
            grant: GRANT,
            resource,
            reason: 0,
        };
        // Our own retire may have crossed it, so the number says nothing.
        let record = ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(900),
            record: ShellContentRecord::ResourceReleased(released),
        };
        let head = self.event_header(ShellFileKind::ResourceReleased);
        let event = encode_shell_file_resource_released(head, &record).unwrap();
        let Progress::Released(live) = self.loan(&event) else {
            panic!("{resource:?}")
        };
        self.streams.returned(live.resource);
        assert!(!self.streams.is_retiring(resource));
    }

    /// Takes one input. False if the connection has to end.
    fn input(
        &mut self,
        action: &str,
        n: &[i64],
        data: &[u8],
        pins: &mut Vec<(i64, Pin)>,
        qid: u64,
    ) -> bool {
        let file = |at: i64| [File::Outputs, File::OutputBindings][at as usize - 1];
        match action {
            "announced" => self.client.announced(data).is_ok(),
            "opened" => {
                pins.push((n[0], self.client.opened(file(n[0]), qid)));
                true
            }
            "read" => {
                let at = pins.iter().position(|(file, _)| *file == n[0]).unwrap();
                self.client.read(pins.remove(at).1, data).is_ok()
            }
            "record" => self.client.discovered(data).is_ok(),
            "result" => match self.client.answered(data) {
                Ok((result, _)) => {
                    if result.status == 1 {
                        self.streams.granted(&self.client, &result);
                    }
                    true
                }
                Err(_) => false,
            },
            "refused" => {
                let kinds = [
                    ShellFileKind::FrameStreamOpen,
                    ShellFileKind::FrameStreamClose,
                    ShellFileKind::FrameCommit,
                    ShellFileKind::ResourceRetire,
                ];
                let kind = kinds.into_iter().find(|kind| *kind as i64 == n[0]).unwrap();
                self.streams
                    .not_taken(kind, TransactionId::from_raw(n[1] as u64));
                true
            }
            "input" => {
                let last = self.streams.last_candidate();
                let known = match decode_input(&self.limits, data) {
                    Ok(PointerInput::Event(event)) => {
                        input::check_event(&self.client, last, &self.pointer, &event)
                            .and_then(|()| self.pointer.event(&event))
                    }
                    Ok(PointerInput::Action(_, action)) => {
                        input::check_action(&self.client, last, &action)
                            .and_then(|()| self.pointer.action(&action).map(|_| ()))
                    }
                    Err(_) => return false,
                };
                known.is_ok() && data[8..16] == 41_u64.to_le_bytes()
            }
            "event" => decode_shell_frame_record(
                data,
                ShellFileClass::Event,
                SHELL_FRAME_REVISION,
                SHELL_FILE_MAX_CANDIDATE_BYTES,
            )
            .is_ok_and(|record| self.streams.event(&self.loans, &record)),
            _ => panic!("{action}"),
        }
    }

    fn state(&self) -> String {
        if self.ended {
            return "ended".into();
        }
        let name = |name: &Option<ContentResourceId>| {
            name.map_or(" -".into(), |name| {
                format!(" {}.{}", name.id, name.generation)
            })
        };
        let names = |pictures: &Pictures| pictures.iter().map(name).collect::<String>();
        let output = |output: &Output| {
            if output.binding_generation == 0 {
                return "none".into();
            }
            let mut text = format!("{:?}", output.frame.state()).to_lowercase();
            if output.frame.has_credit() {
                text += "+";
            }
            text += &names(&output.shown);
            if let Some((next, _)) = &output.next {
                text += &format!(" >{}", names(next));
            }
            text
        };
        let outputs: Vec<String> = self.streams.outputs.iter().map(output).collect();
        outputs.join(" | ")
    }

    /// What may not change when a request is not made.
    fn kept(&self) -> String {
        let s = &self.streams;
        let numbers = (s.stream, s.candidate, s.transaction);
        format!(
            "{numbers:?} {:?} {:?} {:?} {:?}",
            s.outputs, s.retiring, self.loans, self.pointer
        )
    }
}

#[test]
fn every_binding_goes_through_the_shared_steps_as_listed() {
    assert_eq!(play(TABLE), (73, 1610));
}

#[test]
fn input_goes_through_the_shared_steps_as_listed() {
    assert_eq!(play(INPUT), (45, 1126));
}

/// Gives the number of cases and steps.
fn play(table: &str) -> (usize, usize) {
    let lines: Vec<_> = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let (mut trial, mut pins, mut cases) = (Trial::new(&[65536, 2, 4]), Vec::new(), 0);
    for (row, line) in lines.iter().enumerate() {
        let cells: Vec<_> = line.split('\t').collect();
        let [name, action, args, hex, answer, state] = cells[..] else {
            panic!("{line}")
        };
        let at = format!("{name}, row {row}: {action} {args}");
        let n: Vec<i64> = args.split(' ').filter_map(|n| n.parse().ok()).collect();
        let (data, before) = (bytes(hex), trial.kept());
        let found = match action {
            "negotiated" => {
                trial = Trial::new(&n);
                pins.clear();
                cases += 1;
                "-".into()
            }
            "picture" => trial.picture(n[0] as u64),
            "returned" => {
                trial.returned(resource(args));
                "ok".into()
            }
            "ask" | "open" | "close" | "commit" | "retire" | "answer" | "ack" => {
                let sent = match action {
                    "ask" => trial.ask(&n),
                    "open" => {
                        let head = header(ShellFileKind::FrameStreamOpen);
                        trial.streams.open(head, &trial.client, n[0] as u64)
                    }
                    "close" => {
                        let head = header(ShellFileKind::FrameStreamClose);
                        trial.streams.close(head, n[0] as u64)
                    }
                    "commit" => trial.commit(&n),
                    "answer" | "ack" => trial.acknowledge(&n),
                    _ => {
                        let head = header(ShellFileKind::ResourceRetire);
                        trial.streams.retire(head, &trial.loans, n[0] as u64)
                    }
                };
                match sent {
                    Ok(mut sent) => {
                        sent[16..24].fill(0);
                        assert_eq!(sent, data, "{at}");
                        "sent"
                    }
                    Err(refused) => {
                        assert_eq!(trial.kept(), before, "{at}");
                        if refused == NotAsked::NotNow {
                            "no"
                        } else {
                            "bad"
                        }
                    }
                }
                .into()
            }
            _ => {
                // An open names the qid that its read has in the table.
                let read = format!("read\t{args} ");
                let next = lines[row..].iter().find_map(|line| line.split_once(&read));
                let qid = next.and_then(|(_, rest)| rest.split('\t').next()?.parse().ok());
                let good = trial.input(action, &n, &data, &mut pins, qid.unwrap_or(0));
                trial.ended |= !good;
                if good { "ok" } else { "end" }.into()
            }
        };
        assert_eq!(
            (found, trial.state()),
            (answer.to_string(), state.to_string()),
            "{at}"
        );
    }
    (cases, lines.len())
}
