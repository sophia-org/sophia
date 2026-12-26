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
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[path = "image_test_authority.rs"]
mod authority;
#[path = "ring_workload/producer.rs"]
mod producer;
#[path = "shell_file_peer.rs"]
mod raw;
#[path = "ring_workload/worker.rs"]
mod worker;
use producer::Producer;
pub use worker::{Worker, WorkerUse};

pub const WIDTH: u32 = 1920;
const SLOTS: usize = 2;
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

/// When the producer offers its next frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pace {
    /// As soon as a slot is free, with both slots in flight.
    Pipelined,
    /// As soon as the previous frame has settled.
    Burst,
    /// On an absolute schedule, and never before the previous frame settled.
    Every(Duration),
}

pub struct Workload {
    pub height: u32,
    pub frames: u64,
    pub fate: fn(u64) -> Fate,
    /// Draws one frame into its slot. `paint`, except in negative controls.
    pub fill: fn(u64, &mut [u8]),
    /// Any pace but `Pipelined` leaves the worker blocked between frames, and
    /// its use is then recorded for each accepted frame.
    pub pace: Pace,
    /// How long to watch the settled run do nothing; zero skips the watch.
    pub idle: Duration,
    /// Never wait for readiness. Only the idle check's negative control.
    pub busy_poll: bool,
}

impl Workload {
    pub fn accepted(height: u32, frames: u64) -> Self {
        Self {
            height,
            frames,
            fate: |_| Fate::Accepted,
            fill: paint,
            pace: Pace::Pipelined,
            idle: Duration::ZERO,
            busy_poll: false,
        }
    }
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

/// What the receiver did while the producer was silent.
#[derive(Clone, Copy, Debug)]
pub struct IdleUse {
    /// Owner passes started by anything but the end of the watch.
    pub passes: u64,
    pub worker: WorkerUse,
}

/// Idle is exactly nothing: with every frame settled no descriptor is ready
/// and no deadline is armed, so the owner stays in one wait and the worker is
/// never scheduled. Neither count depends on how loaded the machine is.
pub fn check_idle(idle: &IdleUse) -> Result<(), String> {
    if idle.passes == 0 && idle.worker.cpu_ns == 0 && idle.worker.switches == 0 {
        Ok(())
    } else {
        Err(format!("work while idle: {idle:?}"))
    }
}

pub struct Run {
    pub offers: Vec<Offered>,
    pub records: Vec<Settled>,
    pub idle: Option<IdleUse>,
    /// The worker's counters before the first frame and after each accepted
    /// one, read before that frame's pixels are checked. Empty if pipelined.
    pub worker: Vec<WorkerUse>,
    /// Frames whose scheduled time had passed before the producer was ready.
    pub overdue: u64,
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
    /// Watch an idle receiver for this long. The producer stays silent.
    Idle(Duration),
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
    let (mut owner, worker) = Worker::of(|| {
        ShellIsbImageOwner::new(limits().max_resource_bytes as usize, 65_536).unwrap()
    });
    let path = transport.socket_path().to_owned();
    let busy_poll = workload.busy_poll;
    let paced = workload.pace != Pace::Pipelined;
    let mut used = if paced {
        vec![worker.usage()]
    } else {
        Vec::new()
    };
    let (ask, asked) = channel();
    let (answer, answered) = channel();
    let bell = rustix::event::eventfd(
        0,
        rustix::event::EventfdFlags::CLOEXEC | rustix::event::EventfdFlags::NONBLOCK,
    )
    .unwrap();
    let ring_bell = bell.try_clone().unwrap();
    let producer = std::thread::spawn(move || {
        Producer::connect(&path, workload.height, ask, ring_bell, answered).run(&workload)
    });

    let started = Instant::now();
    let mut progress = started;
    let mut negotiated = false;
    let mut leases: VecDeque<(u64, ContentResourceLease)> = VecDeque::new();
    let mut hold: Option<(u64, usize)> = None;
    let mut holding = false;
    let mut past_deadline = false;
    let mut applied = 0;
    let mut watch: Option<IdleWatch> = None;
    let mut idle = None;
    // A pass is owed that no descriptor will report.
    let mut runnable = true;
    loop {
        // A producer failure is the cause; report it instead of the stall.
        if producer.is_finished() {
            producer.join().unwrap();
            panic!("producer left before the workload finished");
        }
        assert!(progress.elapsed() < WAIT, "ring workload stalled");
        if !std::mem::take(&mut runnable) {
            let mark = watch.as_ref().map(|watch| watch.mark);
            wait(&transport, &owner, &bell, holding, mark, busy_poll);
        }
        if let Some(measured) = watch.as_mut().and_then(|watch| watch.pass(&worker)) {
            idle = Some(measured);
            watch = None;
            progress = Instant::now();
            answer.send(true).unwrap();
        }
        if !negotiated {
            negotiated = transport
                .poll_negotiation(&mut epochs, 65_536)
                .unwrap()
                .is_some();
            runnable = negotiated;
            continue;
        }
        let now = started.elapsed().as_millis() as u64;
        // Session's order: the wire, then images, then resource records. The
        // producer may be unwinding; its own panic is reported above.
        if transport.service_owner_turn(&mut epochs).is_err() {
            runnable = true;
            continue;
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
        let Ok(count) = transport.service_content_resources(&mut epochs, now) else {
            runnable = true;
            continue;
        };
        applied += count;
        if holding && applied >= hold.expect("held result").1 {
            holding = false;
            hold = None;
            runnable = true;
        }
        let _ = rustix::io::read(&bell, &mut [0; 8]);
        let Ok(asked) = asked.try_recv() else {
            continue;
        };
        progress = Instant::now();
        match asked {
            Ask::Lease(frame) => {
                if paced {
                    used.push(worker.usage());
                }
                let store = epochs.resources(GRANT).unwrap();
                leases.push_back((frame, store.lease(GRANT, resource(frame)).unwrap()));
                if leases.len() > SLOTS {
                    let (frame, lease) = leases.pop_front().unwrap();
                    inspect(frame, lease.cpu_bytes().unwrap());
                    // Session learns of a dropped lease by collecting again.
                    runnable = true;
                }
            }
            Ask::HoldResult(offer, after) => hold = Some((offer, after)),
            Ask::PastDeadline(value) => past_deadline = value,
            Ask::Idle(length) => {
                watch = Some(IdleWatch::new(length));
                continue; // answered when the watch ends
            }
            Ask::DropLeases => {
                for (frame, lease) in leases.drain(..) {
                    inspect(frame, lease.cpu_bytes().unwrap());
                }
                runnable = true;
            }
            Ask::Finish => break,
        }
        answer.send(true).unwrap();
    }
    assert_eq!(owner.pending(), 0);
    assert_eq!(
        epochs.resources(GRANT).unwrap().usage(),
        ContentMemoryUsage::default(),
        "every byte charge is returned"
    );
    answer.send(true).unwrap();
    let mut run = producer.join().unwrap();
    run.idle = idle;
    run.worker = used;
    transport.disconnect(&mut epochs).unwrap();
    drop(transport);
    assert!(!directory.exists());
    run
}

/// Waits as Session's owner does (`shell_component_connections.rs`): on the
/// transport, on the worker while it owes a result, and to the next deadline.
fn wait(
    transport: &ShellComponentTransport,
    owner: &ShellIsbImageOwner,
    bell: &OwnedFd,
    holding: bool,
    mark: Option<Instant>,
    busy_poll: bool,
) {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = vec![PollFd::new(bell, PollFlags::IN)];
    transport.visit_poll_fds(|fd| fds.push(fd));
    // A held result stays ready; the owner would spin on it.
    if owner.pending() != 0 && !holding {
        fds.push(PollFd::from_borrowed_fd(owner.readiness(), PollFlags::IN));
    }
    let now = Instant::now();
    let mut timeout = transport.authentication_wait(now).min(WAIT);
    for at in owner.deadline().into_iter().chain(mark) {
        timeout = timeout.min(at.saturating_duration_since(now));
    }
    if transport.output_pending() {
        timeout = timeout.min(Duration::from_millis(1));
    }
    if busy_poll {
        timeout = Duration::ZERO;
    }
    match poll(&mut fds, Some(&Timespec::try_from(timeout).unwrap())) {
        Ok(_) | Err(rustix::io::Errno::INTR) => {}
        Err(error) => panic!("wait: {error}"),
    }
}

struct IdleWatch {
    mark: Instant,
    length: Duration,
    before: Option<WorkerUse>,
    passes: u64,
}

impl IdleWatch {
    /// Work already under way, such as the last receipt, gets this to finish.
    const SETTLE: Duration = Duration::from_millis(50);

    fn new(length: Duration) -> Self {
        Self {
            mark: Instant::now() + Self::SETTLE,
            length,
            before: None,
            passes: 0,
        }
    }

    /// Counts one owner pass, or starts or ends the watch at its mark.
    fn pass(&mut self, worker: &Worker) -> Option<IdleUse> {
        if Instant::now() < self.mark {
            self.passes += 1;
            return None;
        }
        match self.before {
            None => {
                self.before = Some(worker.usage());
                self.passes = 0;
                self.mark = Instant::now() + self.length;
                None
            }
            Some(before) => Some(IdleUse {
                passes: self.passes,
                worker: worker.usage().since(before),
            }),
        }
    }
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
