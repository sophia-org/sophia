//! A long run of shell frames through the production pixel ring: real 9P,
//! image channel, resource store, image owner and worker, in one process.
//!
//! The producer runs on its own thread and the Session side on the caller's.
//! Nothing here decides an outcome by timing: where an outcome depends on
//! order, the Session side holds its own service until the order is fixed.
use sophia_protocol::{shell_files::*, *};
use sophia_runtime::owned_ring_protocol::{
    CAPABILITY, CONTROL_FILE, Event, EventKind, Identity, Offer, Registration, SOURCE_KIND,
};
use sophia_runtime::{
    ContentAllocationSnapshot, ContentEpochRegistry, ContentMemoryUsage, ContentResourceLease,
    OwnedCopyImageRequest, OwnedRingGeometry, OwnedSlotIdentity, ProtectionBackendKind,
    ProtectionDomainEvidence, ProtectionDomainRole, ShellComponentTransport,
    ShellContentAdmissionPolicy, ShellIsbImageOwner,
};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[path = "image_test_authority.rs"]
mod authority;
#[path = "shell_file_peer.rs"]
mod raw;

pub const WIDTH: u32 = 1920;
const SLOTS: usize = 2;
const PIXEL_OFFSET: usize = 4096;
const WAIT: Duration = Duration::from_secs(10);
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 1,
    content_grant_epoch: 1,
};
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 1,
    generation: 1,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 1,
    generation: 1,
};
const IDENTITY: Identity = Identity {
    grant: GRANT,
    channel: 1,
    ring: 1,
    generation: 1,
};

/// The one outcome an offer is made to have.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fate {
    Accepted,
    /// The slot's generation word is not the offered one.
    WrongGeneration,
    /// The last pixel is brighter than its alpha.
    Unpremultiplied,
    /// The offer names a topology that is not current, so it is refused
    /// before any copy.
    StaleTopology,
    /// Session first sees the offer after its deadline.
    Expired,
    /// The client cancels after admission and before Session takes the result.
    Cancelled,
}

impl Fate {
    /// Resource status, reason, and whether the release reports a changed
    /// generation.
    fn outcome(self) -> (u16, ContentReason, bool) {
        match self {
            Self::Accepted => (2, ContentReason::None, false),
            Self::WrongGeneration => (3, ContentReason::Malformed, true),
            Self::Unpremultiplied => (3, ContentReason::Malformed, false),
            Self::StaleTopology => (3, ContentReason::Stale, false),
            Self::Expired => (3, ContentReason::Timeout, false),
            Self::Cancelled => (4, ContentReason::Cancelled, false),
        }
    }
}

pub struct Workload {
    pub height: u32,
    pub frames: u64,
    pub fate: fn(u64) -> Fate,
    /// Draws one frame into its slot. `paint`, except in negative controls.
    pub fill: fn(u64, &mut [u8]),
}

/// Opaque pixels that depend on the frame and on the pixel's place, so a
/// stale, shifted or torn frame differs from the expected one.
pub fn paint(frame: u64, bytes: &mut [u8]) {
    let (pixels, rest) = bytes.as_chunks_mut::<4>();
    assert!(rest.is_empty());
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let mixed = (frame << 32 | index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        *pixel = ((mixed ^ mixed >> 29) as u32 | 0xff00_0000).to_le_bytes();
    }
}

/// Compares every byte of an accepted frame with an independent drawing of it.
pub fn check_pixels(frame: u64, height: u32, bytes: &[u8]) -> Result<(), String> {
    let mut expected = vec![0; WIDTH as usize * height as usize * 4];
    paint(frame, &mut expected);
    if bytes == expected {
        return Ok(());
    }
    let at = bytes.iter().zip(&expected).position(|(a, b)| a != b);
    Err(format!(
        "frame {frame}: {} bytes, expected {}, first difference at {at:?}",
        bytes.len(),
        expected.len()
    ))
}

#[derive(Clone, Copy, Debug)]
pub struct Offered {
    pub request: OwnedCopyImageRequest,
    pub fate: Fate,
}

/// Settlement records, in the order the journal delivered them.
#[derive(Clone, Debug)]
pub enum Settled {
    Outcome(TransactionId, ContentResourceStatus),
    SlotReleased(Event),
}

/// Every offer has exactly its own outcome and then exactly one slot release.
pub fn check_settlement(offers: &[Offered], records: &[Settled]) -> Result<(), String> {
    // Per offer: outcome seen, release seen.
    let mut seen = vec![(false, false); offers.len()];
    for record in records {
        let resource = match record {
            Settled::Outcome(_, status) => status.resource,
            Settled::SlotReleased(event) => event.resource,
        };
        let index = offers
            .iter()
            .position(|offer| offer.request.resource == resource)
            .ok_or_else(|| format!("record for nothing offered: {record:?}"))?;
        let Offered { request, fate } = offers[index];
        let offer = request.slot.offer;
        let (status, reason, changed) = fate.outcome();
        let (outcome, released) = &mut seen[index];
        match record {
            Settled::Outcome(transaction, got) => {
                if std::mem::replace(outcome, true) {
                    return Err(format!("offer {offer}: second outcome {got:?}"));
                }
                let expected = if fate == Fate::Cancelled {
                    cancel_transaction(offer)
                } else {
                    TransactionId::from_raw(offer)
                };
                if (got.grant, got.status, got.reason, *transaction)
                    != (GRANT, status, reason as u16, expected)
                {
                    return Err(format!("offer {offer}: {fate:?} settled as {record:?}"));
                }
            }
            Settled::SlotReleased(got) => {
                if !*outcome {
                    return Err(format!("offer {offer}: released before its outcome"));
                }
                if std::mem::replace(released, true) {
                    return Err(format!("offer {offer}: slot released twice"));
                }
                if (got.identity, got.slot, got.reason, got.changed_generation)
                    != (IDENTITY, request.slot, reason as u16, changed)
                {
                    return Err(format!("offer {offer}: {fate:?} released as {got:?}"));
                }
            }
        }
    }
    match seen.iter().position(|seen| *seen != (true, true)) {
        Some(index) => Err(format!("unsettled at the end: {:?}", offers[index])),
        None => Ok(()),
    }
}

pub struct Run {
    pub offers: Vec<Offered>,
    pub records: Vec<Settled>,
}

/// What the producer asks of the Session side. Each request is answered.
enum Ask {
    /// Lease an accepted frame, as a renderer does.
    Lease(u64),
    /// After admitting this offer, hold its result until Session has applied
    /// this many resource records. A second answer says whether it was held.
    HoldResult(u64, usize),
    /// Service images as if every offer's deadline had passed.
    PastDeadline(bool),
    /// Inspect and drop the remaining leases.
    DropLeases,
    Finish,
}

/// Runs the workload and hands every accepted frame's bytes to `inspect`.
/// A frame stays leased while later frames overwrite its slot, and is
/// inspected only then, so `inspect` also sees any damage from slot reuse.
pub fn run(workload: Workload, mut inspect: impl FnMut(u64, &[u8])) -> Run {
    let name = std::thread::current().name().unwrap_or("run").to_owned();
    let directory =
        std::env::temp_dir().join(format!("shell-ring-workload-{}-{name}", std::process::id()));
    let (mut transport, mut epochs) = listen(&directory, workload.height);
    let mut owner = ShellIsbImageOwner::new(limits().max_resource_bytes as usize, 65_536).unwrap();
    let path = transport.socket_path().to_owned();
    let (ask, asked) = channel();
    let (answer, answered) = channel();
    let producer = std::thread::spawn(move || {
        Producer::connect(&path, workload.height, ask, answered).run(&workload)
    });

    let started = Instant::now();
    let mut progress = started;
    let mut negotiated = false;
    let mut leases: VecDeque<(u64, ContentResourceLease)> = VecDeque::new();
    let mut hold: Option<(u64, usize)> = None;
    let mut holding = false;
    let mut past_deadline = false;
    let mut applied = 0;
    loop {
        // A producer failure is the cause; report it instead of the stall.
        if producer.is_finished() {
            producer.join().unwrap();
            panic!("producer left before the workload finished");
        }
        assert!(progress.elapsed() < WAIT, "ring workload stalled");
        if !negotiated {
            negotiated = transport
                .poll_negotiation(&mut epochs, 65_536)
                .unwrap()
                .is_some();
            continue;
        }
        let now = started.elapsed().as_millis() as u64;
        // The producer may be unwinding; its own panic is reported above.
        if transport.service_owner_turn(&mut epochs).is_err() {
            continue;
        }
        let Ok(count) = transport.service_content_resources(&mut epochs, now) else {
            continue;
        };
        applied += count;
        if holding && applied >= hold.expect("held result").1 {
            holding = false;
            hold = None;
        }
        if !holding {
            let late = if past_deadline {
                2 * WAIT
            } else {
                Duration::ZERO
            };
            owner
                .service(&mut transport, &mut epochs, now, Instant::now() + late)
                .unwrap();
            if let Some((offer, _)) = hold {
                let store = epochs.resources(GRANT).unwrap();
                // Nothing else is in flight, so any staging is this offer's.
                if store.usage().staging != 0 {
                    holding = true;
                    answer.send(true).unwrap();
                } else if store.lease(GRANT, resource(offer)).is_ok() {
                    // The worker finished within the admitting service.
                    hold = None;
                    answer.send(false).unwrap();
                }
            }
        }
        match asked.try_recv() {
            Err(_) => {
                std::thread::yield_now();
                continue;
            }
            Ok(Ask::Lease(frame)) => {
                let store = epochs.resources(GRANT).unwrap();
                leases.push_back((frame, store.lease(GRANT, resource(frame)).unwrap()));
                if leases.len() > SLOTS {
                    let (frame, lease) = leases.pop_front().unwrap();
                    inspect(frame, lease.cpu_bytes().unwrap());
                }
            }
            Ok(Ask::HoldResult(offer, after)) => {
                hold = Some((offer, after));
            }
            Ok(Ask::PastDeadline(value)) => past_deadline = value,
            Ok(Ask::DropLeases) => {
                for (frame, lease) in leases.drain(..) {
                    inspect(frame, lease.cpu_bytes().unwrap());
                }
            }
            Ok(Ask::Finish) => break,
        }
        progress = Instant::now();
        answer.send(true).unwrap();
    }
    assert_eq!(owner.pending(), 0);
    assert_eq!(
        epochs.resources(GRANT).unwrap().usage(),
        ContentMemoryUsage::default(),
        "every byte charge is returned"
    );
    answer.send(true).unwrap();
    let run = producer.join().unwrap();
    transport.disconnect(&mut epochs).unwrap();
    drop(transport);
    assert!(!directory.exists());
    run
}

fn limits() -> ContentLimits {
    ContentLimits::prototype(GRANT)
}

/// One resource per offer; the store wants new ids in rising order.
fn resource(offer: u64) -> ContentResourceId {
    ContentResourceId {
        id: offer,
        generation: 1,
    }
}

fn cancel_transaction(offer: u64) -> TransactionId {
    TransactionId::from_raw(1_000_000 + offer)
}

/// A Session-side transport with the limits Session publishes for a panel
/// (`shell_component_connections/images.rs`) and one granted allocation.
fn listen(directory: &Path, height: u32) -> (ShellComponentTransport, ContentEpochRegistry) {
    let mut transport = ShellComponentTransport::bind_for_supervised_uid(
        directory,
        rustix::process::geteuid().as_raw(),
    )
    .unwrap();
    transport
        .authorize_authenticated_peer(
            &ProtectionDomainEvidence {
                backend: ProtectionBackendKind::Bubblewrap,
                supervisor_pid: std::process::id(),
                peer_pid: std::process::id(),
                roles: [ProtectionDomainRole::MetadataShell].into(),
            },
            Box::new(authority::Factory),
        )
        .unwrap();
    let limits = limits();
    let default_ring = OwnedRingGeometry::new(1, limits.max_resource_bytes as usize).unwrap();
    transport
        .configure_image_channel(
            ShellImageDiscovery {
                connection_epoch: 1,
                channel_generation: 1,
                endpoint: sophia_runtime::image_channel::IMAGE_ENDPOINT_BASENAME.into(),
                source_kinds: SOURCE_KIND,
                max_offers: 4,
                max_packets_per_turn: 1,
                hello_timeout_ms: 250,
                validation_timeout_ms: limits.transfer_timeout_ms,
                validation_chunk_bytes: 65_536,
                capture_interest_timeout_ms: 500,
                formats_generation: 1,
                limits_generation: 1,
            },
            ShellImageLimits {
                channel_generation: 1,
                limits_generation: 1,
                max_resource_bytes: limits.max_resource_bytes,
                max_sealed_backing_bytes: limits.max_resident_bytes
                    + limits.max_retiring_bytes
                    + default_ring.source_bytes() as u64,
                max_dma_source_bytes: 0,
                max_renderer_allocation_bytes: 0,
                max_renderer_entries: 0,
                max_offers: 4,
                max_validation_jobs: 4,
                max_capture_jobs: 0,
                max_admitted_outputs: limits.max_outputs,
                max_format_rows_per_output: 256,
                max_width: limits.max_width_px,
                max_height: limits.max_height_px,
                validation_timeout_ms: limits.transfer_timeout_ms,
                capture_interest_timeout_ms: 500,
                validation_chunk_bytes: 65_536,
                max_packets_per_turn: 1,
            },
            ShellImageFormats {
                channel_generation: 1,
                formats_generation: 1,
                limits_generation: 1,
                rows: vec![],
            },
            ShellImageRoleBounds {
                max_resource_bytes: limits.max_resource_bytes,
                max_width: limits.max_width_px,
                max_height: limits.max_height_px,
                max_admitted_outputs: limits.max_outputs,
                transfer_slots: limits.max_open_transfers,
            },
        )
        .unwrap();
    let mut epochs = ContentEpochRegistry::new(64 << 20).unwrap();
    transport.reserve_content(&mut epochs, limits).unwrap();
    grant_allocation(&mut epochs, height);
    transport
        .begin_file_negotiation(
            &epochs,
            1,
            Duration::from_secs(3),
            ShellContentAdmissionPolicy::Granted {
                discrete_input: false,
            },
        )
        .unwrap();
    (transport, epochs)
}

fn grant_allocation(epochs: &mut ContentEpochRegistry, height: u32) {
    let store = epochs.allocations_mut(GRANT).unwrap();
    store
        .publish_outputs(
            TransactionId::from_raw(1),
            1,
            vec![ContentOutputFactsEntry {
                output: OUTPUT,
                local_width: WIDTH,
                local_height: 1080,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            }],
        )
        .unwrap();
    store
        .request(
            TransactionId::from_raw(2),
            ContentAllocationRequest {
                grant: GRANT,
                output: OUTPUT,
                allocation_request_id: 1,
                operation: 1,
                role: 1,
                edge: 1,
                prior: ContentAllocationId::default(),
                parent: ContentAllocationId::default(),
                parent_presentation_epoch: 0,
                anchor_parent_rect: ContentPixelRect::default(),
                desired_width: WIDTH,
                desired_height: height,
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
                output: OUTPUT,
                allocation: ALLOCATION,
                scale_generation: 1,
                scale_numerator: 1,
                scale_denominator: 1,
                role: 1,
                edge: 1,
                margins: ContentMargins::default(),
                logical: ContentLogicalRect {
                    x: 0,
                    y: 0,
                    width: WIDTH,
                    height,
                },
                pixel: ContentPixelRect {
                    x: 0,
                    y: 0,
                    width: WIDTH,
                    height,
                },
                parent: ContentAllocationId::default(),
                anchor_parent_rect: ContentPixelRect::default(),
                allowed_reservation_extent: height,
            },
            &[],
        )
        .unwrap();
    // The producer uses this allocation directly and never asks for one.
    while store.take_event().is_some() {}
}

/// Files the producer keeps open; `raw::Peer` owns fids 1 to 5.
const CONTROL: u32 = 7;

struct Producer {
    peer: raw::Peer,
    // Closing the image channel ends the ring.
    _image: std::os::fd::OwnedFd,
    ring: sophia_linux_peer::ProducerRing,
    geometry: OwnedRingGeometry,
    height: u32,
    ask: Sender<Ask>,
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
    fn connect(path: &Path, height: u32, ask: Sender<Ask>, answered: Receiver<bool>) -> Self {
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
    fn run(mut self, workload: &Workload) -> Run {
        for frame in 1..=workload.frames {
            let fate = (workload.fate)(frame);
            let slot = (frame % SLOTS as u64) as usize;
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
