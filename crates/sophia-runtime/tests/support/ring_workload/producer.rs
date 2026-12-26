//! The client half: one authenticated peer that fills and offers slots.
use super::*;

pub struct Producer {
    client: RingClient,
    height: u32,
    ask: Sender<Ask>,
    bell: OwnedFd,
    answered: Receiver<bool>,
    busy: [bool; SLOTS],
    offers: Vec<Offered>,
    records: Vec<Settled>,
    /// Records already acted on.
    followed: usize,
    submissions: u64,
    resource_records: usize,
    receipts: u64,
    leased: usize,
    returned: usize,
}

impl Producer {
    pub fn connect(
        path: &Path,
        height: u32,
        ask: Sender<Ask>,
        bell: OwnedFd,
        answered: Receiver<bool>,
    ) -> Self {
        Self {
            client: RingClient::connect(
                path,
                GRANT,
                SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER,
                height,
            ),
            height,
            ask,
            bell,
            answered,
            busy: [false; SLOTS],
            offers: Vec::new(),
            records: Vec::new(),
            followed: 0,
            submissions: 1,
            resource_records: 0,
            receipts: 1,
            leased: 0,
            returned: 0,
        }
    }

    /// Keeps both slots in flight; the two cases that change the Session
    /// side's service run alone.
    pub fn run(mut self, workload: &Workload) -> Run {
        let first_due = Instant::now();
        let mut overdue = 0;
        for frame in 1..=workload.frames {
            let fate = (workload.fate)(frame);
            let slot = (frame % SLOTS as u64) as usize;
            if workload.pace != Pace::Pipelined {
                self.settle_all();
            }
            if let Pace::Every(period) = workload.pace {
                let due = first_due + period * (frame - 1) as u32;
                match due.checked_duration_since(Instant::now()) {
                    Some(early) => std::thread::sleep(early),
                    None => overdue += u64::from(frame > 1),
                }
            }
            if matches!(fate, Fate::Cancelled | Fate::Expired) {
                self.settle_all();
            }
            while self.busy[slot] {
                self.settle_one();
            }
            match fate {
                Fate::Cancelled => {
                    let cancel = self.resource_records + 1;
                    self.request(Ask::HoldResult(frame, cancel));
                    self.offer(frame, slot, fate, workload.fill);
                    if self.answer() {
                        self.submit(
                            ShellFileKind::ResourceCancel,
                            cancel_transaction(frame),
                            ShellContentRecord::ResourceCancel(ContentResourceCancel {
                                grant: GRANT,
                                resource: resource(frame),
                            }),
                        );
                    } else {
                        self.offers.last_mut().unwrap().fate = Fate::Accepted;
                    }
                    self.settle_all();
                }
                Fate::Expired => {
                    self.request(Ask::PastDeadline(true));
                    self.offer(frame, slot, fate, workload.fill);
                    self.settle_all();
                    self.request(Ask::PastDeadline(false));
                }
                _ => self.offer(frame, slot, fate, workload.fill),
            }
        }
        self.settle_all();
        if !workload.idle.is_zero() {
            // The last frames are still leased, as on a screen at rest.
            self.request(Ask::Idle(workload.idle));
        }
        self.request(Ask::DropLeases);
        while self.returned < self.leased {
            self.pump();
        }
        // Later than every settlement: anything extra would be queued by now.
        self.client.peer.no_event();
        self.request(Ask::Finish);
        Run {
            offers: self.offers,
            records: self.records,
            idle: None,
            worker: Vec::new(),
            overdue,
        }
    }

    fn offer(&mut self, frame: u64, slot: usize, fate: Fate, fill: fn(u64, &mut [u8])) {
        let generation = 2 * frame;
        let written = generation + 2 * u64::from(fate == Fate::WrongGeneration);
        let request = OwnedCopyImageRequest {
            slot: OwnedSlotIdentity {
                offer: frame,
                slot,
                generation,
            },
            resource: resource(frame),
            allocation: ALLOCATION,
            output: OUTPUT,
            topology_generation: 1 + u64::from(fate == Fate::StaleTopology),
            width: WIDTH,
            height: self.height,
        };
        self.client.offer(request, written, |pixels| {
            fill(frame, pixels);
            if fate == Fate::Unpremultiplied {
                *pixels.last_chunk_mut().unwrap() = [1, 0, 0, 0];
            }
        });
        self.busy[slot] = true;
        self.offers.push(Offered { request, fate });
    }

    fn settle_all(&mut self) {
        while self.busy.contains(&true) || self.followed < self.records.len() {
            self.settle_one();
        }
    }

    /// Takes the next settlement record and does what a client owes for it.
    fn settle_one(&mut self) {
        while self.records.len() == self.followed {
            self.pump();
        }
        let record = self.records[self.followed].clone();
        self.followed += 1;
        match record {
            Settled::Outcome(_, status) if status.status == 2 => {
                self.request(Ask::Lease(status.resource.id));
                self.leased += 1;
                self.submit(
                    ShellFileKind::ResourceRetire,
                    TransactionId::from_raw(2_000_000 + status.resource.id),
                    ShellContentRecord::ResourceRetire(ContentResourceRetire {
                        grant: GRANT,
                        resource: status.resource,
                    }),
                );
            }
            Settled::Outcome(..) => {}
            Settled::SlotReleased(event) => self.busy[event.slot.slot] = false,
        }
    }

    fn request(&mut self, ask: Ask) {
        self.ask.send(ask).unwrap();
        rustix::io::write(&self.bell, &1u64.to_ne_bytes()).unwrap();
        assert!(self.answer());
    }

    fn answer(&mut self) -> bool {
        self.answered.recv_timeout(WAIT).unwrap()
    }

    fn submit(
        &mut self,
        kind: ShellFileKind,
        transaction: TransactionId,
        record: ShellContentRecord,
    ) {
        self.submissions += 1;
        self.resource_records += 1;
        let header = header(kind, self.submissions);
        let body = ShellFileTransactionRecord {
            transaction,
            record,
        };
        let bytes = match kind {
            ShellFileKind::ResourceCancel => encode_shell_file_resource_cancel(header, &body),
            _ => encode_shell_file_resource_retire(header, &body),
        }
        .unwrap();
        assert_eq!(self.client.peer.submit(&bytes).0, 119);
        while self.receipts < self.submissions {
            self.pump();
        }
        self.client.peer.clear();
    }

    /// Files one journal record.
    fn pump(&mut self) {
        let bytes = self.client.event();
        if bytes.get(4..8) == Some(b"D4E1") {
            let event = Event::decode(&bytes).unwrap();
            assert_eq!(event.kind, EventKind::SlotReleased);
            self.records.push(Settled::SlotReleased(event));
            return;
        }
        let record =
            decode_shell_file_record_at_revision(&bytes, ShellFileClass::Event, 10).unwrap();
        match record.header.kind {
            ShellFileKind::Submitted => self.receipts += 1,
            ShellFileKind::ResourceReleased => self.returned += 1,
            ShellFileKind::ResourceStatus => {
                let decoded = decode_shell_file_resource_status_at_revision(&bytes, 10).unwrap();
                let ShellContentRecord::ResourceStatus(status) = decoded.record else {
                    panic!("resource status holds {:?}", decoded.record);
                };
                self.records
                    .push(Settled::Outcome(decoded.transaction, status));
            }
            kind => panic!("unexpected journal record {kind:?}"),
        }
    }
}

fn header(kind: ShellFileKind, submission_id: u64) -> ShellFileHeader {
    ShellFileHeader {
        kind,
        connection_epoch: 1,
        submission_id,
        sequence: 0,
    }
}
