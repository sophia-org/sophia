//! A menu closed while its picture is being copied, then opened again on the
//! same source. Real: the authenticated pixel file, the intake helper, the
//! resource store, and the transport's open, close, grant and invalidate calls.
//! Supplied: login, output facts and the allocation request. No Session.
use super::*;
use crate::private_transfer::{Grant, PullExit, PullPanel, Receiver, Scope, Target, Writer};
use crate::shell_transport::files::panel::listener::Pending;
use crate::shell_transport::{ShellTransportError, negotiation_panel::LAUNCHER_PULL};
use crate::{ContentResourceLease, ContentStoreProfile};
use rustix::process::{Pid, Signal, kill_process};
use sophia_protocol::shell_files::*;
use std::fs::File;
use std::os::unix::fs::FileExt;

type Fid = sophia_9p_client::records::Fid;
type WireErrno = sophia_9p_client::records::Errno;

const SCALE_GENERATION: u64 = 71;
/// The join names its channel after the grant.
const CHANNEL: u64 = GRANT.content_grant_epoch;
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 21,
    generation: 5,
};
/// Another connected output. The menu never opens there unless a test says so.
const OTHER: ContentOutputId = ContentOutputId {
    id: 22,
    generation: 5,
};
/// The second opening is narrower, so an old extent cannot pass as a new one.
const WIDTHS: [u32; 2] = [640, 320];
const HEIGHT: u32 = 64;
const CAPACITY: usize = (WIDTHS[0] * HEIGHT * 4) as usize;

fn opening(n: u64) -> NativeLauncherOpening {
    NativeLauncherOpening {
        grant: GRANT,
        opening: n,
        output: OUTPUT,
        catalog_generation: 8,
        state_revision: 1,
    }
}

fn allocation(n: u64) -> ContentAllocationSnapshot {
    let width = WIDTHS[n as usize - 1];
    ContentAllocationSnapshot {
        native_opening: Some(n),
        output: OUTPUT,
        allocation: ContentAllocationId {
            id: 10 + n,
            generation: 1,
        },
        scale_generation: SCALE_GENERATION,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 3,
        edge: 1,
        margins: Default::default(),
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width,
            height: HEIGHT,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width,
            height: HEIGHT,
        },
        parent: Default::default(),
        anchor_parent_rect: Default::default(),
        allowed_reservation_extent: 0,
    }
}

fn facts(output: ContentOutputId) -> ContentOutputFactsEntry {
    ContentOutputFactsEntry {
        output,
        local_width: 1280,
        local_height: 720,
        scale_generation: SCALE_GENERATION,
        scale_numerator: 1,
        scale_denominator: 1,
    }
}

/// An SP1O for opening `n`: one transfer number and one resource generation.
fn offer(n: u64, number: u64, generation: u64) -> Vec<u8> {
    let a = allocation(n);
    let mut b = b"SP1O".to_vec();
    b.extend(128u32.to_le_bytes());
    for word in [
        GRANT.connection_epoch,
        GRANT.content_grant_epoch,
        CHANNEL,
        number,
        1,
        generation,
        a.allocation.id,
        a.allocation.generation,
        OUTPUT.id,
        OUTPUT.generation,
        TOPOLOGY,
    ] {
        b.extend(word.to_le_bytes());
    }
    let width = a.pixel.width;
    for word in [width, HEIGHT, width * 4, 1, 0, 0, width, HEIGHT] {
        b.extend(word.to_le_bytes());
    }
    b
}

/// Opaque pixels, different at every position and for every seed.
fn picture(n: u64, seed: u8) -> Vec<u8> {
    let count = WIDTHS[n as usize - 1] * HEIGHT;
    (0..count)
        .flat_map(|i| [i as u8, (i >> 8) as u8, seed, 255])
        .collect()
}

#[derive(Debug, Eq, PartialEq)]
enum Event {
    Request(u64),
    Status(u64, u16, u16),
    Release(u64, u64),
    Other(ShellFileKind),
}

struct Menu {
    bound: Bound,
    client: Pipeline,
    file: Fid,
    events: Fid,
    offset: u64,
    source: File,
    exit: PullExit,
    accounts: PanelBudget,
    transaction: u64,
    _writer: Writer,
}

impl Menu {
    fn new() -> Self {
        Self::on(&[OUTPUT])
    }

    /// One authenticated launcher with its first opening and allocation bound.
    fn on(outputs: &[ContentOutputId]) -> Self {
        let (f, client, root) =
            Fixture::attach_over(4096, UnixStream::pair().unwrap(), LAUNCHER_PULL);
        // Only the transport is reused here. This role has its own store.
        let mut bound = Bound::with_count(f, 1);
        let limits = ContentLimits::prototype(GRANT);
        let mut epochs = ContentEpochRegistry::new(limits.max_session_retiring_bytes).unwrap();
        epochs
            .admit_with_profile(limits, ContentStoreProfile::NativeLauncher)
            .unwrap();
        bound.epochs = epochs;
        bound.state.capabilities = LAUNCHER_PULL;
        bound.state.store_grant = GRANT;
        let charge = Receiver::source_charge(CAPACITY).unwrap();
        let accounts = PanelBudget {
            bytes: ImageBudget::new(3 * charge),
            sources: ImageBudget::new(1),
        };
        let target = SurfaceId::new(0, 1);
        let grant = Grant {
            scope: Scope {
                connection: GRANT.connection_epoch,
                grant: GRANT.content_grant_epoch,
                channel: CHANNEL,
                target: Target::Component(target),
            },
            max_width: WIDTHS[0] as i32,
            max_height: HEIGHT as i32,
            capacity: CAPACITY,
            queue_bytes: charge,
        };
        let (mut lane, exit) = PullPanel::prepare(grant, &accounts).unwrap();
        let (source, writer) = lane.local_producer();
        let mut menu = Self {
            bound,
            client,
            file: root,
            events: root,
            offset: 0,
            source,
            exit,
            accounts,
            transaction: 100,
            _writer: writer,
        };
        // Session arms the lane by supervised PID. Here the peer is supplied.
        lane.local_peer();
        let (report, faults) = std::sync::mpsc::sync_channel(1);
        menu.bound.faults = Some(faults);
        let pending = Pending::local_pull(GRANT, menu.accounts.clone(), report, lane);
        menu.bound.wire().listener = Some(pending);
        let t = menu.tx();
        menu.connection()
            .publish_content_output_facts(t, TOPOLOGY, outputs.iter().copied().map(facts).collect())
            .unwrap();
        menu.open(1);
        menu.grant(1).unwrap();
        menu.file = menu.fid(root, b"pixel-pull-v1", 2);
        menu.events = menu.fid(root, b"events", 0);
        assert_eq!(menu.discovery(), menu.expected_discovery(1));
        menu.drain_events();
        menu
    }

    fn tx(&mut self) -> TransactionId {
        self.transaction += 1;
        tx(self.transaction)
    }
    fn connection(&mut self) -> crate::ShellTransportConnection<'_> {
        self.bound.state.connection(&mut self.bound.epochs)
    }
    fn reply(&mut self) -> Reply {
        self.bound.reply(&mut self.client)
    }
    fn fid(&mut self, root: Fid, name: &[u8], mode: u32) -> Fid {
        let (_, fid) = self.client.walk(root, &[name]).unwrap();
        assert!(matches!(self.reply(), Reply::Walk(qids) if qids.len() == 1));
        self.client.lopen(fid, mode).unwrap();
        assert!(matches!(self.reply(), Reply::Lopen { .. }));
        fid
    }

    fn open(&mut self, n: u64) {
        self.open_on(n, OUTPUT);
    }
    fn open_on(&mut self, n: u64, output: ContentOutputId) {
        let t = self.tx();
        let opening = NativeLauncherOpening {
            output,
            ..opening(n)
        };
        self.connection()
            .publish_native_launcher_opening(t, opening)
            .unwrap();
    }

    /// The client's request is supplied. The grant that binds the source is not.
    fn grant(&mut self, n: u64) -> Result<(), ShellTransportError> {
        self.grant_on(n, OUTPUT)
    }
    fn grant_on(&mut self, n: u64, output: ContentOutputId) -> Result<(), ShellTransportError> {
        let t = self.tx();
        let a = ContentAllocationSnapshot {
            output,
            ..allocation(n)
        };
        self.bound
            .epochs
            .allocations_mut(GRANT)
            .unwrap()
            .request_native_launcher(
                t,
                NativeLauncherAllocationRequest {
                    grant: GRANT,
                    opening: n,
                    output,
                    request_id: n,
                    prior: Default::default(),
                    operation: 1,
                    edge: 1,
                    desired_width: a.logical.width,
                    desired_height: a.logical.height,
                    margins: Default::default(),
                },
                NativeLauncherOpening {
                    output,
                    ..opening(n)
                },
                0,
            )
            .unwrap();
        self.connection().grant_content_allocation(n, a, &[])
    }

    fn close(&mut self, n: u64) {
        let t = self.tx();
        self.connection()
            .close_native_launcher(opening(n), t, ContentReason::Cancelled)
            .unwrap();
    }
    fn invalidate(&mut self, n: u64) {
        let t = self.tx();
        self.connection()
            .invalidate_content_allocation(t, allocation(n).allocation, ContentReason::Revoked)
            .unwrap();
    }
    /// The rule Session waits for before it publishes another opening.
    fn settled(&mut self, n: u64) -> bool {
        self.connection().poll_io().unwrap();
        self.connection()
            .closed_native_owners_settled(opening(n))
            .unwrap()
    }

    fn expected_discovery(&self, n: u64) -> Vec<u8> {
        let mut b = b"SP1D".to_vec();
        b.extend(88u32.to_le_bytes());
        let a = allocation(n);
        for word in [
            GRANT.connection_epoch,
            GRANT.content_grant_epoch,
            CHANNEL,
            TOPOLOGY,
            a.allocation.id,
            a.allocation.generation,
            OUTPUT.id,
            OUTPUT.generation,
            u64::from(a.pixel.width),
            u64::from(HEIGHT),
        ] {
            b.extend(word.to_le_bytes());
        }
        b
    }
    fn discovery(&mut self) -> Vec<u8> {
        self.client.read(self.file, 0, 88).unwrap();
        let Reply::Read(b) = self.reply() else {
            panic!("discovery")
        };
        b.to_vec()
    }

    fn paint(&self, bytes: &[u8]) {
        self.source.write_all_at(bytes, 0).unwrap();
    }
    fn write(&mut self, offer: &[u8]) -> Reply {
        self.client.write(self.file, 0, offer).unwrap();
        self.reply()
    }
    fn accepted(&mut self, offer: &[u8]) {
        let reply = self.write(offer);
        assert!(matches!(reply, Reply::Write(128)), "{reply:?}");
    }
    /// A refusal neither writes a record nor starts a copy.
    fn refused(&mut self, offer: &[u8], errno: WireErrno, why: &str) {
        let reply = self.write(offer);
        assert!(
            matches!(&reply, Reply::Error(e) if *e == errno),
            "{why}: {reply:?}"
        );
        assert_eq!(self.drain_events(), [], "{why}");
        assert_eq!(self.bound.wire().export().issued_panel(), None, "{why}");
    }

    fn drain_events(&mut self) -> Vec<Event> {
        self.connection().poll_io().unwrap();
        let mut bytes = Vec::new();
        while self.offset < self.bound.wire().export().journal().size() {
            self.client.read(self.events, self.offset, 4096).unwrap();
            let Reply::Read(b) = self.reply() else {
                panic!("events")
            };
            self.offset += b.len() as u64;
            bytes.extend_from_slice(&b);
        }
        let mut events = Vec::new();
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let pixel = rest.starts_with(b"SP1");
            let at = if pixel { 4 } else { 0 };
            let size = u32::from_le_bytes(rest[at..at + 4].try_into().unwrap()) as usize;
            let (record, next) = rest.split_at(size);
            rest = next;
            let word = |at: usize| u64::from_le_bytes(record[at..at + 8].try_into().unwrap());
            events.push(if pixel {
                match &record[..4] {
                    b"SP1Q" => Event::Request(word(40)),
                    b"SP1R" => Event::Release(word(40), word(88)),
                    other => panic!("{other:?}"),
                }
            } else if let Ok(status) = decode_shell_file_resource_status(record) {
                let ShellContentRecord::ResourceStatus(s) = status.record else {
                    panic!("status")
                };
                Event::Status(status.transaction.raw(), s.status, s.reason)
            } else {
                let header = decode_shell_file_record_at_revision(record, ShellFileClass::Event, 8)
                    .unwrap()
                    .header;
                Event::Other(header.kind)
            });
        }
        events
    }

    fn signal(&self, signal: Signal, state: &str) {
        let pid = self.exit.pid();
        kill_process(Pid::from_raw(pid as i32).unwrap(), signal).unwrap();
        let until = Instant::now() + WAIT;
        while std::fs::read_to_string(format!("/proc/{pid}/status"))
            .unwrap()
            .lines()
            .any(|line| line.starts_with("State:\tT"))
            != (state == "stopped")
        {
            assert!(Instant::now() < until, "helper not {state}");
            std::thread::yield_now();
        }
    }

    /// Issues a copy that cannot finish: the helper is stopped first.
    fn issue_held(&mut self) {
        // The first copy waits until the helper has reported itself ready.
        self.paint(&picture(1, 1));
        self.accepted(&offer(1, 1, 1));
        self.signal(Signal::STOP, "stopped");
        assert_eq!(self.bound.visit(), Ok(Some(Step::Progress)));
        assert_eq!(self.bound.visit(), Ok(Some(Step::Waiting)));
        assert_eq!(self.drain_events(), [Event::Request(1)]);
        assert!(self.bound.wire().export().issued_panel().is_some());
    }

    /// Visits until the dismissed copy has been given up.
    fn abandon(&mut self) {
        let until = Instant::now() + WAIT;
        while self.bound.wire().export().issued_panel().is_some() {
            assert!(Instant::now() < until);
            let step = self.bound.visit();
            assert!(matches!(step, Ok(None | Some(Step::Waiting))), "{step:?}");
            std::thread::yield_now();
        }
    }

    fn lease(&mut self, generation: u64) -> Option<ContentResourceLease> {
        let resource = ContentResourceId { id: 1, generation };
        let store = self.bound.epochs.resources_mut(GRANT).unwrap();
        store.lease(GRANT, resource).ok()
    }

    /// Copies one picture for opening `n` and compares every byte.
    fn show(&mut self, n: u64, number: u64, generation: u64) {
        let pixels = picture(n, 9);
        self.paint(&pixels);
        self.accepted(&offer(n, number, generation));
        let until = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < until);
            match self.bound.visit() {
                Ok(Some(Step::Complete)) => break,
                Ok(Some(Step::Progress | Step::Waiting)) => std::thread::yield_now(),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(
            self.drain_events(),
            [
                Event::Request(number),
                Event::Status(number, 2, 0),
                Event::Release(number, 0)
            ]
        );
        let lease = self.lease(generation).expect("picture");
        assert_eq!(lease.cpu_bytes().unwrap(), pixels);
    }
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn a_menu_joins_on_its_opening_output_beside_other_outputs() {
    let _slot = resident_test_slot();
    let third = ContentOutputId { id: 23, ..OUTPUT };
    for outputs in [
        &[OTHER, OUTPUT][..],
        &[OUTPUT, OTHER],
        &[OTHER, OUTPUT, third],
    ] {
        // `on` checks that discovery names the opening's output and no other.
        Menu::on(outputs).show(1, 1, 1);
        let mut menu = Menu::on(outputs);
        menu.close(1);
        menu.invalidate(1);
        assert!(menu.settled(1));
        menu.open(2);
        menu.grant(2).unwrap();
        assert_eq!(menu.discovery(), menu.expected_discovery(2));
        menu.drain_events();
        menu.show(2, 1, 1);
    }
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn a_menu_reopened_on_another_output_is_refused_and_never_rebound() {
    let _slot = resident_test_slot();
    let mut menu = Menu::on(&[OTHER, OUTPUT]);
    menu.close(1);
    menu.invalidate(1);
    assert!(menu.settled(1));
    menu.open_on(2, OTHER);
    assert!(menu.grant_on(2, OTHER).is_err());
    assert_eq!(menu.discovery(), menu.expected_discovery(1));
}

const CANCELLED: u16 = ContentReason::Cancelled as u16;

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn a_copy_issued_before_dismissal_is_discarded_and_old_offers_stay_refused() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    let helper = menu.exit.pid();
    menu.issue_held();
    menu.close(1);
    // The copy may still be reading the source. Nothing says it is free, the
    // held file still answers for the old allocation, and no offer gets in.
    assert_eq!(menu.bound.visit(), Ok(Some(Step::Waiting)));
    assert!(
        menu.drain_events()
            .iter()
            .all(|event| matches!(event, Event::Other(_)))
    );
    assert!(!menu.settled(1), "settled during the copy");
    assert_eq!(menu.discovery(), menu.expected_discovery(1));
    let reply = menu.write(&offer(1, 2, 2));
    assert!(matches!(&reply, Reply::Error(e) if *e == WireErrno::ESTALE));
    menu.invalidate(1);
    assert!(!menu.settled(1), "settled during the copy");
    menu.drain_events();

    menu.signal(Signal::CONT, "running");
    menu.abandon();
    assert_eq!(
        menu.drain_events(),
        [
            Event::Status(1, 4, CANCELLED),
            Event::Release(1, u64::from(CANCELLED))
        ]
    );
    assert!(menu.lease(1).is_none(), "a dismissed picture was published");
    assert!(menu.settled(1));

    menu.open(2);
    assert_eq!(menu.discovery(), menu.expected_discovery(1));
    menu.grant(2).unwrap();
    assert_eq!(menu.discovery(), menu.expected_discovery(2));
    menu.drain_events();

    menu.refused(&offer(1, 1, 1), WireErrno::EALREADY, "exact replay");
    menu.refused(&offer(1, 2, 2), WireErrno::ESTALE, "old allocation");
    menu.refused(&offer(2, 1, 2), WireErrno::EALREADY, "used number");
    menu.refused(&offer(2, 2, 1), WireErrno::ESTALE, "cancelled generation");
    let mut old_size = offer(1, 2, 2);
    old_size[56..72].copy_from_slice(&offer(2, 2, 2)[56..72]);
    menu.refused(&old_size, WireErrno::EINVAL, "old size");

    // None of the refusals used up the number or the generation.
    menu.show(2, 2, 2);
    assert!(menu.lease(1).is_none());
    assert_eq!(menu.exit.pid(), helper);
    assert!(!menu.exit.reaped());
    assert_eq!(menu.accounts.sources.used(), 1);
    assert!(menu.bound.faults.as_ref().unwrap().try_recv().is_err());
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn an_offer_not_yet_issued_at_dismissal_is_cancelled_without_a_copy() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.accepted(&offer(1, 1, 1));
    menu.close(1);
    assert_eq!(menu.bound.visit(), Ok(None));
    let events = menu.drain_events();
    assert!(!events.contains(&Event::Request(1)), "{events:?}");
    assert!(events.contains(&Event::Status(1, 4, CANCELLED)));
    assert!(events.contains(&Event::Release(1, u64::from(CANCELLED))));
    menu.invalidate(1);
    assert!(menu.settled(1));
    menu.open(2);
    menu.grant(2).unwrap();
    menu.drain_events();
    menu.refused(&offer(2, 2, 1), WireErrno::ESTALE, "cancelled generation");
    menu.show(2, 2, 2);
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn an_offer_cancelled_in_a_live_opening_leaves_the_next_one_usable() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.accepted(&offer(1, 1, 1));
    let Bound { state, epochs, .. } = &mut menu.bound;
    let files = state.wire.as_mut().unwrap().export_mut();
    files
        .cancel_waiting(0, 1, epochs.resources_mut(GRANT))
        .unwrap();
    menu.drain_events();
    menu.show(1, 2, 2);
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn a_grant_before_the_old_copy_settles_does_not_rebind_the_source() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.issue_held();
    menu.close(1);
    menu.invalidate(1);
    // Session would wait for settlement. The transport must refuse by itself.
    menu.open(2);
    assert!(menu.grant(2).is_err());
    assert_eq!(menu.discovery(), menu.expected_discovery(1));
    let reply = menu.write(&offer(2, 2, 2));
    assert!(matches!(&reply, Reply::Error(e) if *e == WireErrno::ESTALE));
    menu.signal(Signal::CONT, "running");
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn a_dismissed_copy_that_never_ends_closes_the_source_without_a_release() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.issue_held();
    menu.close(1);
    menu.drain_events();
    let (_, deadline) = menu.bound.wire().export().transfer_interest().unwrap();
    let stop = menu.connection().service_panel_transfer(deadline, 82);
    assert_eq!(stop, Err(PanelStop::Transfer(Errno::EIO)));
    assert!(!menu.bound.wire().export().disclose_transfer());
    let events = menu.drain_events();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Event::Release(..))),
        "{events:?}"
    );
    assert!(menu.lease(1).is_none());
    // The producer may still hold the source, so its place is not returned.
    assert_eq!(menu.accounts.sources.used(), 1);
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn pressure_cancels_only_a_waiting_menu_offer_and_spends_its_generation() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.accepted(&offer(1, 1, 1));
    assert_eq!(
        menu.connection()
            .service_panel_under_pressure(Instant::now(), 82, true),
        Ok(None)
    );
    assert!(menu.bound.wire().export().issued_panel().is_none());
    assert_eq!(
        menu.drain_events(),
        [
            Event::Status(1, 4, CANCELLED),
            Event::Release(1, u64::from(CANCELLED)),
        ]
    );
    assert!(menu.lease(1).is_none());
    menu.refused(&offer(1, 2, 1), WireErrno::ESTALE, "cancelled generation");
    menu.show(1, 2, 2);
}

#[test]
#[ignore = "requires /usr/bin/sophia-intake"]
fn pressure_leaves_an_issued_menu_copy_and_its_deadline_intact() {
    let _slot = resident_test_slot();
    let mut menu = Menu::new();
    menu.issue_held();
    let (_, deadline) = menu.bound.wire().export().transfer_interest().unwrap();
    assert_eq!(
        menu.connection()
            .service_panel_under_pressure(Instant::now(), 82, true),
        Ok(Some(Step::Waiting))
    );
    assert!(menu.drain_events().is_empty());
    assert_eq!(
        menu.bound.wire().export().transfer_interest().unwrap().1,
        deadline
    );
    menu.signal(Signal::CONT, "running");
    loop {
        let now = Instant::now();
        assert!(now < deadline);
        match menu
            .connection()
            .service_panel_under_pressure(now, 83, true)
        {
            Ok(Some(Step::Complete)) => break,
            Ok(Some(Step::Progress | Step::Waiting)) => std::thread::yield_now(),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        menu.drain_events(),
        [Event::Status(1, 2, 0), Event::Release(1, 0)]
    );
    let image = menu.lease(1).expect("issued picture");
    assert_eq!(image.cpu_bytes().unwrap(), picture(1, 1));
}
