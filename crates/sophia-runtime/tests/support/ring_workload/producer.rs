//! The client half: one authenticated peer that fills and offers slots.
use super::*;

/// Files the producer keeps open; `raw::Peer` owns fids 1 to 5.
const CONTROL: u32 = 7;
const PIXEL_OFFSET: usize = 4096;

pub struct Producer {
    peer: raw::Peer,
    // Closing the image channel ends the ring.
    _image: OwnedFd,
    ring: sophia_linux_peer::ProducerRing,
    geometry: OwnedRingGeometry,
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
        let mut peer = raw::Peer::connect(path);
        peer.set_revision(10);
        let version = [
            65_536u32.to_le_bytes().as_slice(),
            &8u16.to_le_bytes(),
            b"9P2000.L",
        ]
        .concat();
        assert_eq!(peer.rpc(100, &version).unwrap().0, 101);
        let auth = [
            10u32.to_le_bytes().as_slice(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(peer.rpc(102, &auth).unwrap().0, 103);
        let attach = [
            1u32.to_le_bytes().as_slice(),
            &10u32.to_le_bytes(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(peer.rpc(104, &attach).unwrap().0, 105);
        peer.open(2, b"events", 0);
        peer.open(3, b"submit", 1);
        peer.open(4, b"ack", 1);
        let negotiate = encode_shell_file_negotiate(
            header(ShellFileKind::Negotiate, 1),
            ShellV1ClientHello {
                minimum_revision: 10,
                maximum_revision: 10,
                required_capabilities: SOPHIA_SHELL_CAPABILITY_DESCRIPTOR_SWITCHER
                    | SOPHIA_SHELL_CAPABILITY_CONTENT_SURFACE
                    | CAPABILITY,
            },
        )
        .unwrap();
        peer.submit_acknowledged(&negotiate, 1);
        let negotiated = peer.next_event();
        decode_shell_file_negotiated(&negotiated).unwrap();
        peer.ack(&negotiated);

        let image = rustix::net::socket_with(
            rustix::net::AddressFamily::UNIX,
            rustix::net::SocketType::SEQPACKET,
            rustix::net::SocketFlags::CLOEXEC,
            None,
        )
        .unwrap();
        let endpoint = path.with_file_name(sophia_runtime::image_channel::IMAGE_ENDPOINT_BASENAME);
        rustix::net::connect(
            &image,
            &rustix::net::SocketAddrUnix::new(&endpoint).unwrap(),
        )
        .unwrap();
        let hello = ShellImagePacket::Hello {
            connection_epoch: 1,
            channel_generation: 1,
        }
        .encode()
        .unwrap();
        rustix::net::send(&image, &hello, rustix::net::SendFlags::NOSIGNAL).unwrap();
        let ready = peer.next_event();
        let record =
            decode_shell_file_record_at_revision(&ready, ShellFileClass::Event, 10).unwrap();
        assert_eq!(record.header.kind, ShellFileKind::ChannelReady);
        peer.ack(&ready);

        let registration = Registration {
            identity: IDENTITY,
            slots: SLOTS,
            pixels: WIDTH as usize * height as usize * 4,
        };
        let geometry = registration.geometry().unwrap();
        peer.open(CONTROL, CONTROL_FILE, 1);
        assert_eq!(peer.write(CONTROL, &registration.encode()).0, 119);
        ring_event(&mut peer, EventKind::RingAdmitted);
        let ring = sophia_linux_peer::ProducerRing::create(geometry.source_bytes()).unwrap();
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = rustix::net::SendAncillaryBuffer::new(&mut space);
        let rights = [ring.source_fd()];
        assert!(control.push(rustix::net::SendAncillaryMessage::ScmRights(&rights)));
        rustix::net::sendmsg(
            &image,
            &[std::io::IoSlice::new(&registration.source_packet())],
            &mut control,
            rustix::net::SendFlags::NOSIGNAL,
        )
        .unwrap();
        ring_event(&mut peer, EventKind::RingReady);
        Self {
            peer,
            _image: image,
            ring,
            geometry,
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
        self.peer.no_event();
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
        let start = slot * self.geometry.slot_extent();
        let bytes = &mut self.ring.bytes_mut()[start..start + self.geometry.slot_extent()];
        let written = generation + 2 * u64::from(fate == Fate::WrongGeneration);
        bytes[..8].copy_from_slice(&written.to_le_bytes());
        let pixels = &mut bytes[PIXEL_OFFSET..][..self.geometry.pixel_bytes()];
        fill(frame, pixels);
        if fate == Fate::Unpremultiplied {
            *pixels.last_chunk_mut().unwrap() = [1, 0, 0, 0];
        }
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
        let record = Offer {
            identity: IDENTITY,
            request,
        }
        .encode();
        let deadline = Instant::now() + WAIT;
        // EAGAIN: Session has not taken the previous offer yet.
        loop {
            match self.peer.write(CONTROL, &record) {
                (119, _) => break,
                (7, error) => assert_eq!(error, 11u32.to_le_bytes(), "offer {frame}"),
                reply => panic!("offer {frame}: {reply:?}"),
            }
            assert!(Instant::now() < deadline, "offer {frame} was never taken");
            std::thread::yield_now();
        }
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
        assert_eq!(self.peer.submit(&bytes).0, 119);
        while self.receipts < self.submissions {
            self.pump();
        }
        self.peer.clear();
    }

    /// Reads, acknowledges and files one journal record.
    fn pump(&mut self) {
        let bytes = self.peer.next_event();
        if bytes.get(4..8) == Some(b"D4E1") {
            let event = Event::decode(&bytes).unwrap();
            acknowledge(&mut self.peer, event.sequence);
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
        acknowledge(&mut self.peer, record.header.sequence);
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

fn acknowledge(peer: &mut raw::Peer, sequence: u64) {
    let ack = encode_shell_file_ack(ShellFileAck {
        connection_epoch: 1,
        sequence,
    })
    .unwrap();
    assert_eq!(peer.write(4, &ack).0, 119);
}

fn ring_event(peer: &mut raw::Peer, kind: EventKind) {
    let event = Event::decode(&peer.next_event()).unwrap();
    assert_eq!((event.kind, event.identity), (kind, IDENTITY));
    acknowledge(peer, event.sequence);
}
