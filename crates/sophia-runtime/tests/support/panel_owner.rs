//! The real connection facade and a common registry. The grant, auth
//! verdicts and placement calls are supplied by this disposable test.
use super::*;
use crate::{
    ContentAllocationSnapshot, ContentEpochRegistry, PanelChannel, PanelOutput, PanelStop,
    ShellComponentTransport, ShellPollRole,
};
use sophia_protocol::*;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicU64;

struct Bound {
    state: ShellComponentTransport,
    epochs: ContentEpochRegistry,
    live: Arc<AtomicBool>,
    checks_left: Arc<std::sync::atomic::AtomicUsize>,
    budget: ImageBudget,
    faults: Option<std::sync::mpsc::Receiver<TransferFault>>,
}

fn snapshot(i: usize) -> ContentAllocationSnapshot {
    let size = site(i).size;
    let width = size.width as u32;
    let height = size.height as u32;
    let scale = 1 + i as u32;
    ContentAllocationSnapshot {
        native_opening: None,
        output: ContentOutputId {
            id: 21 + i as u64,
            generation: 5,
        },
        allocation: ContentAllocationId {
            id: 11 + i as u64,
            generation: 1,
        },
        scale_generation: 71 + i as u64,
        scale_numerator: scale,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: Default::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: width / scale,
            height: height / scale,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width,
            height,
        },
        parent: Default::default(),
        anchor_parent_rect: Default::default(),
        allowed_reservation_extent: height,
    }
}
fn tx(n: u64) -> TransactionId {
    TransactionId::from_raw(n)
}

impl Bound {
    fn new(f: Fixture) -> Self {
        Self::with_count(f, 2)
    }

    fn with_count(f: Fixture, count: usize) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "panel-owner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let state = ShellComponentTransport::bind_for_supervised_uid(
            path,
            rustix::process::geteuid().as_raw(),
        )
        .unwrap();
        Self::with_transport(f, state, count)
    }

    fn with_transport(f: Fixture, mut state: ShellComponentTransport, count: usize) -> Self {
        let limits = ContentLimits::prototype(GRANT);
        let mut epochs = ContentEpochRegistry::new(limits.max_session_retiring_bytes).unwrap();
        epochs.admit(limits.clone()).unwrap();
        state.content_grant = Some(GRANT);
        state.content_limits = Some(limits);
        state.wire = Some(Box::new(f.wire));
        state.capabilities = CAPABILITIES;
        let store = epochs.allocations_mut(GRANT).unwrap();
        let outputs = (0..count).map(|i| {
            let s = snapshot(i);
            ContentOutputFactsEntry {
                output: s.output,
                local_width: s.logical.width,
                local_height: [1080, 720, 480][i],
                scale_generation: s.scale_generation,
                scale_numerator: s.scale_numerator,
                scale_denominator: 1,
            }
        });
        store
            .publish_outputs(tx(70), TOPOLOGY, outputs.collect())
            .unwrap();
        for i in 0..count {
            let s = snapshot(i);
            let n = 1 + i as u64;
            store
                .request(
                    tx(70 + n),
                    ContentAllocationRequest {
                        grant: GRANT,
                        output: s.output,
                        allocation_request_id: n,
                        operation: 1,
                        role: 1,
                        edge: 1,
                        prior: Default::default(),
                        parent: Default::default(),
                        parent_presentation_epoch: 0,
                        anchor_parent_rect: Default::default(),
                        desired_width: s.logical.width,
                        desired_height: s.logical.height,
                        margins: Default::default(),
                    },
                    &[],
                    0,
                )
                .unwrap();
            store.grant(n, s, &[]).unwrap();
        }
        while store.take_event().is_some() {}
        Self {
            state,
            epochs,
            live: f.live,
            checks_left: f.checks_left,
            budget: f.budget,
            faults: None,
        }
    }

    fn wire(&mut self) -> &mut ShellFileWire {
        self.state.wire.as_mut().unwrap()
    }
    fn config(&mut self, socket: UnixStream) -> PanelChannel {
        self.config_for(socket, 2)
    }
    fn config_for(&mut self, socket: UnixStream, count: usize) -> PanelChannel {
        let (report, faults) = std::sync::mpsc::sync_channel(1);
        self.faults = Some(faults);
        PanelChannel {
            admission: self.wire().server.export().admission_context().unwrap(),
            grant: GRANT,
            topology: TOPOLOGY,
            channel: 17,
            outputs: (0..count)
                .map(|i| PanelOutput {
                    output: snapshot(i).output,
                    allocation: snapshot(i).allocation,
                    target: site(i).target,
                })
                .collect(),
            engine: EngineInstance::next().unwrap(),
            budget: test_budget(&self.budget),
            socket,
            report,
        }
    }
    fn start(&mut self, c: PanelChannel) -> Result<(), PanelStop> {
        self.state
            .connection(&mut self.epochs)
            .start_panel_transfer(c, Instant::now())
    }
    fn visit(&mut self) -> Result<Option<Step>, PanelStop> {
        self.state
            .connection(&mut self.epochs)
            .service_panel_transfer(Instant::now(), 82)
    }
    fn watches(&self) -> usize {
        let mut n = 0;
        self.state.visit_poll_roles(|role, _| {
            if matches!(role, ShellPollRole::ImageSocket) {
                n += 1
            }
        });
        n
    }
    fn reply(&mut self, c: &mut Pipeline) -> Reply {
        let until = Instant::now() + WAIT;
        loop {
            c.poll().unwrap();
            self.wire().turn().unwrap();
            c.poll().unwrap();
            if let Some((_, reply)) = c.take_reply() {
                return reply;
            }
            assert!(Instant::now() < until);
        }
    }
}

#[test]
fn mere_attachment_neither_selects_the_trial_nor_authenticates_a_different_binding() {
    let _resident_slot = resident_test_slot();
    let (f, _client, _root) = Fixture::attach(1024);
    let mut bound = Bound::new(f);
    assert_eq!(bound.visit(), Ok(None));
    for mismatch in [
        "context",
        "grant",
        "topology",
        "allocation",
        "output",
        "duplicate",
    ] {
        let (rx, _tx) = UnixStream::pair().unwrap();
        let mut c = bound.config(rx);
        match mismatch {
            "context" => c.admission.client_id = ClientAdmissionId::from_raw(900),
            "grant" => c.grant.content_grant_epoch += 1,
            "topology" => c.topology += 1,
            "allocation" => c.outputs[0].allocation.generation += 1,
            "output" => c.outputs[1].output.id += 1,
            "duplicate" => c.outputs[1] = c.outputs[0],
            _ => unreachable!(),
        }
        let stop = bound.start(c).unwrap_err();
        if mismatch == "topology" {
            assert_eq!(stop, PanelStop::OutputChange);
        }
        if matches!(mismatch, "allocation" | "output") {
            assert_eq!(stop, PanelStop::AllocationLost);
        }
        assert!(!bound.wire().export().disclose_transfer());
        assert_eq!(bound.budget.used(), 0);
        assert_eq!(bound.watches(), 0);
    }
}

#[test]
fn rehearsal_refuses_just_the_repeated_target_before_debit() {
    let _resident_slot = resident_test_slot();
    let (fixture, _client, _root) = Fixture::attach(1024);
    let mut bound = Bound::new(fixture);
    let (rx, _tx) = UnixStream::pair().unwrap();
    let mut config = bound.config(rx);
    let [first, second] = config.outputs.as_mut_slice() else {
        panic!()
    };
    assert_ne!(first.output, second.output);
    assert_ne!(first.allocation, second.allocation);
    second.target = first.target;
    assert_eq!(bound.start(config), Err(PanelStop::Transfer(Errno::EINVAL)));
    assert!(!bound.wire().export().disclose_transfer());
    assert_eq!((bound.budget.used(), bound.watches()), (0, 0));
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    assert!(!bound.budget.disposal_started());

    // The same two live allocations with their own targets still work.
    let (rx, _tx) = UnixStream::pair().unwrap();
    let valid = bound.config(rx);
    bound.start(valid).unwrap();
    assert!(bound.wire().export().disclose_transfer());
    assert!(bound.budget.used() > 0);
}

// Check the private panel owner with a matching channel and one real
// allocation per output. A stale or mismatched topology also stops setup.
#[test]
fn private_panel_admits_one_or_two_live_targets_and_refuses_three_before_debit() {
    let _resident_slot = resident_test_slot();
    for count in 1..=3 {
        let (fixture, _client, _root) = Fixture::attach(1024);
        let mut bound = Bound::with_count(fixture, count);
        let (rx, _tx) = UnixStream::pair().unwrap();
        let config = bound.config_for(rx, count);
        assert_eq!(config.outputs.len(), count);
        let store = bound.epochs.allocations(GRANT).unwrap();
        assert_eq!(store.facts_generation(), config.topology);
        assert_eq!(store.outputs().len(), count);
        assert_eq!(store.snapshots().len(), count);
        for output in &config.outputs {
            let panel = store.panel_allocation(output.allocation).unwrap();
            assert_eq!(panel.output, output.output);
        }
        if count <= 2 {
            bound.start(config).unwrap();
            assert!(bound.wire().export().disclose_transfer());
            assert!(bound.budget.used() > 0);
        } else {
            assert_eq!(bound.start(config), Err(PanelStop::OutputChange));
            assert!(!bound.wire().export().disclose_transfer());
            assert_eq!((bound.budget.used(), bound.watches()), (0, 0));
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            assert!(!bound.budget.disposal_started());
        }
    }
}

#[test]
fn rehearsal_checks_the_output_count_even_with_the_current_generation() {
    let _resident_slot = resident_test_slot();
    for count in [1, 3] {
        let (fixture, _client, _root) = Fixture::attach(1024);
        let mut bound = Bound::new(fixture);
        let store = bound.epochs.allocations_mut(GRANT).unwrap();
        let mut facts = store.outputs().to_vec();
        if count == 1 {
            store
                .invalidate(
                    tx(96),
                    snapshot(1).allocation,
                    ContentReason::AllocationLost,
                )
                .unwrap();
            facts.pop();
        } else {
            let mut third = facts[1].clone();
            third.output.id += 1;
            facts.push(third);
        }
        store.publish_outputs(tx(97), TOPOLOGY + 1, facts).unwrap();
        assert_eq!(store.outputs().len(), count);
        let generation = store.facts_generation();
        let (rx, _tx) = UnixStream::pair().unwrap();
        let mut config = bound.config(rx);
        config.topology = generation;
        assert_eq!(
            bound.start(config),
            Err(PanelStop::OutputChange),
            "{count} live outputs"
        );
        assert!(!bound.wire().export().disclose_transfer());
        assert_eq!((bound.budget.used(), bound.watches()), (0, 0));
        #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
        assert!(!bound.budget.disposal_started());
    }
}

#[test]
fn losing_a_live_allocation_or_admission_during_receive_exposes_no_pixels() {
    let _resident_slot = resident_test_slot();
    for cause in [
        "allocation",
        "connection",
        "epoch",
        "disconnect",
        "last-byte",
        "closed",
        "short-stream",
        "outputs",
    ] {
        let (f, mut client, root) = Fixture::attach(1024);
        let mut b = Bound::new(f);
        let (rx, mut stream) = UnixStream::pair().unwrap();
        let cfg = b.config(rx);
        b.start(cfg).unwrap();
        assert_eq!(b.watches(), 0);
        let (_, file) = client.walk(root, &[b"pixel-transfer-v1"]).unwrap();
        assert!(matches!(b.reply(&mut client),Reply::Walk(ref q) if q.len()==1));
        client.lopen(file, 2).unwrap();
        assert!(matches!(b.reply(&mut client), Reply::Lopen { .. }));
        let mut meta = first();
        meta[64..72].copy_from_slice(&1u64.to_le_bytes());
        client.write(file, 0, &meta).unwrap();
        assert!(matches!(b.reply(&mut client), Reply::Write(128)));
        assert_eq!(b.watches(), 0);
        assert_eq!(b.visit(), Ok(Some(Step::Progress)));
        assert_eq!(b.watches(), 1);
        stream.write_all(&1u64.to_le_bytes()).unwrap();
        stream.write_all(&184320u64.to_le_bytes()).unwrap();
        stream.write_all(&[255; 123]).unwrap();
        assert!(matches!(
            b.visit(),
            Ok(Some(Step::Waiting | Step::Progress))
        ));
        assert!(b.epochs.resources(GRANT).unwrap().usage().staging > 0);
        match cause {
            "allocation" => b
                .epochs
                .allocations_mut(GRANT)
                .unwrap()
                .invalidate(
                    tx(98),
                    snapshot(0).allocation,
                    ContentReason::AllocationLost,
                )
                .unwrap(),
            "connection" => b.live.store(false, Ordering::SeqCst),
            "last-byte" => {
                // Leave one alpha byte for a turn with exactly one successful
                // authority check. Publication must spend a second check.
                let mut left = 184320 - 123 - 1;
                while left != 0 {
                    let len = left.min(8192);
                    stream.write_all(&[255; 8192][..len]).unwrap();
                    left -= len;
                    assert_eq!(b.visit(), Ok(Some(Step::Progress)));
                }
                assert_eq!(b.visit(), Ok(Some(Step::Waiting)));
                b.checks_left.store(1, Ordering::SeqCst);
                stream.write_all(&[255]).unwrap();
            }
            "outputs" => {
                let a = b.epochs.allocations_mut(GRANT).unwrap();
                a.publish_outputs(tx(98), TOPOLOGY + 1, a.outputs().to_vec())
                    .unwrap();
            }
            "closed" => b.state.peer_closed = true,
            "short-stream" => stream.shutdown(std::net::Shutdown::Write).unwrap(),
            "epoch" => b.state.content_grant = None,
            "disconnect" => assert!(b.epochs.disconnect(GRANT)),
            _ => unreachable!(),
        }
        let visit = b.visit();
        let label = match cause {
            "outputs" => "outputs_changed",
            "allocation" => "allocation_lost",
            "closed" => "peer_closed",
            "short-stream" => "transfer_failed",
            _ => "custody_ended",
        };
        assert_eq!(visit.unwrap_err().label(), label, "{cause}");
        if cause == "last-byte" {
            assert_eq!(visit, Err(PanelStop::Custody(Errno::EACCES)));
            assert_eq!(b.checks_left.load(Ordering::SeqCst), 0);
        }
        assert_eq!(b.watches(), 0);
        assert!(!b.wire().export().disclose_transfer());
        assert_eq!(b.budget.used(), 0);
        assert_eq!(b.visit(), Ok(None));
        if let Some(store) = b.epochs.resources(GRANT) {
            assert!(store.quiescent());
            assert_eq!(store.usage().resident, 0);
            assert_eq!(store.usage().staging, 0);
        }
        let other = b.config(UnixStream::pair().unwrap().0);
        assert!(b.start(other).is_err());
    }
}

/// The ordinary registry owns both the resource and the submitted candidate.
/// The launcher, placement result, scene commands and display completion are
/// still supplied. Test the same bytes on two different allocation scales.
#[test]
#[ignore = "needs SOPHIA_RENDER_PEER in an offline Linux guest"]
fn owner_renders_both_output_scales_through_the_epoch_registry() {
    let _resident_slot = resident_test_slot();
    let program = std::env::var_os("SOPHIA_RENDER_PEER").unwrap();
    let reference = Command::new(&program)
        .env_clear()
        .arg("--reference")
        .output()
        .unwrap();
    assert!(reference.status.success());
    let bytes = reference.stdout;
    assert_eq!(bytes.len(), 860160);
    let (mut f, peer) = Fixture::new(560);
    let (rx, tx) = UnixStream::pair().unwrap();
    let mut child = Child(
        Command::new(program)
            .env_clear()
            .arg("--store")
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .stdout(Stdio::from(OwnedFd::from(tx)))
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + WAIT;
    while !f.wire.export().attached() {
        assert!(Instant::now() < end);
        f.wire.turn().unwrap();
        std::thread::yield_now();
    }
    f.select();
    let mut b = Bound::new(f);
    let channel = b.config(rx);
    b.start(channel).unwrap();
    let mut seen = Vec::new();
    let mut offset = 0;
    let mut closed = false;
    let mut watched = 0;
    loop {
        assert!(Instant::now() < end, "{} pictures", seen.len());
        if !closed {
            match b.wire().turn() {
                Ok(()) => {}
                Err(ShellTransportError::NotConnected) => closed = true,
                Err(e) => panic!("{e:?}"),
            }
        }
        if !closed && b.wire().export().disclose_transfer() {
            watched += b.watches();
            if b.visit().unwrap() == Some(Step::Complete) {
                let n = seen.len();
                let i = n % 2;
                let s = snapshot(i);
                let a = b
                    .epochs
                    .allocations(GRANT)
                    .unwrap()
                    .panel_allocation(s.allocation)
                    .unwrap()
                    .clone();
                assert_eq!(a, s);
                let id = ContentResourceId {
                    id: 9 + i as u64,
                    generation: 1 + (n / 2) as u64,
                };
                let (store, candidates) = b.epochs.active_parts_mut(GRANT).unwrap();
                let image = scene::submit_bound(candidates, store, n, id, &a);
                assert_eq!(
                    image.description().rendered_scale_numerator,
                    s.scale_numerator
                );
                assert_eq!(
                    image.description().rendered_scale_denominator,
                    s.scale_denominator
                );
                assert_eq!(image.description().grant, GRANT);
                let len = (a.pixel.width * a.pixel.height * 4) as usize;
                assert!(
                    image.bytes() == &bytes[offset..offset + len],
                    "different pixels in {n}"
                );
                offset += len;
                assert!(store.pending_event().is_none());
                assert_eq!(b.watches(), 0);
                seen.push(image);
            }
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success(), "{status:?} after {} pictures", seen.len());
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(seen.len(), 4);
    assert_eq!(offset, bytes.len());
    assert!(watched >= 4);
    assert_eq!(b.watches(), 0);
    assert_eq!(b.wire().export().journal().records(), 0);
    assert!(b.epochs.disconnect(GRANT));
    assert!(b.epochs.retired_bytes() > 0);
    assert!(seen[0].bytes() == &bytes[..1920 * 24 * 4]);
    drop(seen);
    b.epochs.collect();
    assert_eq!(b.epochs.retired_bytes(), 0);
    #[cfg(feature = "experimental-resident-transfer")]
    b.budget.check_disposals();
    assert_eq!(b.budget.used(), 0);
}

#[path = "panel_life.rs"]
mod life;

#[path = "panel_sleep.rs"]
mod sleep;

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "panel_sheet.rs"]
mod sheet;

#[cfg(all(
    feature = "experimental-panel-loan",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "sheet_interop.rs"]
mod sheet_interop;

#[cfg(all(
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "launcher_reopen.rs"]
mod launcher_reopen;
