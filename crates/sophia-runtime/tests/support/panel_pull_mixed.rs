//! The revision 10 mixed sequence on the authenticated 9P export. The
//! fixture supplies login, allocation and clock. The resource store and
//! helper own the real reservations, reads, validation and retirement.
use super::*;
use crate::private_transfer::{Failure, Grant, PullExit, PullPanel, Scope, Target, Writer};
use crate::shell_transport::files::export::transfer::Feed;
use crate::{ContentResourceLease, ContentResourceStore};
use rustix::process::{Pid, Signal, kill_process};
use sophia_protocol::{ContentResourceId, ContentResourceRetire, TransactionId, shell_files::*};
use std::fs::File;
use std::os::unix::fs::FileExt;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Case {
    Accept,
    Generation,
    Topology,
    Malformed,
    Expired,
    Cancel,
}

impl Case {
    fn mixed(n: u64) -> Self {
        match n % 12 {
            2 => Self::Generation,
            4 => Self::Malformed,
            7 => Self::Topology,
            9 => Self::Expired,
            11 => Self::Cancel,
            _ => Self::Accept,
        }
    }
}

fn open(f: &mut Fixture, c: &mut Pipeline, root: Fid, name: &[u8], mode: u32) -> Fid {
    let (_, fid) = c.walk(root, &[name]).unwrap();
    assert!(matches!(f.reply(c), Reply::Walk(qids) if qids.len() == 1));
    c.lopen(fid, mode).unwrap();
    assert!(matches!(f.reply(c), Reply::Lopen { .. }));
    fid
}

fn resource(n: u64) -> ContentResourceId {
    ContentResourceId {
        id: n,
        generation: 1,
    }
}

struct Trial {
    f: Fixture,
    height: u32,
    bytes: usize,
    charge: u64,
    destinations: u64,
    client: Pipeline,
    file: Fid,
    events: Fid,
    ack: Fid,
    source: File,
    writer: Writer,
    exit: PullExit,
    offset: u64,
    sequence: u64,
    last: Option<(u64, ContentResourceLease)>,
}

impl Trial {
    fn new(accounts: &PanelBudget, height: u32) -> Self {
        Self::with_profile(accounts, height, false)
    }
    fn with_profile(accounts: &PanelBudget, height: u32, paired: bool) -> Self {
        let capabilities = if paired { 0x3004_0783 } else { 0x1000_0783 };
        let (mut f, mut client, root) =
            Fixture::attach_over(2048, UnixStream::pair().unwrap(), capabilities);
        let bytes = 1920 * height as usize * 4;
        let charge = bytes as u64 + 4096;
        let mut target = site(0);
        target.size.height = height as i32;
        if paired {
            target.target = SurfaceId::new(0, 1);
        }
        f.sites[0] = target;
        f.sites.truncate(1);
        f.budget = accounts.bytes.clone();
        f.store = Some(ContentResourceStore::new(ContentLimits::prototype(GRANT)).unwrap());
        let grant = Grant {
            scope: Scope {
                connection: GRANT.connection_epoch,
                grant: GRANT.content_grant_epoch,
                channel: 17,
                target: Target::Component(target.target),
            },
            max_width: 1920,
            max_height: height as i32,
            capacity: bytes,
            queue_bytes: charge,
        };
        let (mut lane, exit) = if paired {
            PullPanel::prepare_with_popout(grant, accounts)
        } else {
            PullPanel::prepare(grant, accounts)
        }
        .unwrap();
        let (source, writer) = lane.local_producer();
        let (report, faults) = std::sync::mpsc::sync_channel(1);
        f.faults = Some(faults);
        let supplied = Supplied {
            report,
            grant: GRANT,
            channel: 17,
            topology: TOPOLOGY,
            sites: f.sites.clone(),
            budget: accounts.clone(),
            socket: Feed::Pull(Box::new(lane)),
            prepaid: None,
            wake: f.wire.server.wake(),
            work: Some(sophia_wake::Wake::new().unwrap().notifier()),
            store_engine: EngineInstance::next(),
        };
        assert!(f.wire.export_mut().supply_transfer(supplied).is_ok());
        let file = open(&mut f, &mut client, root, b"pixel-pull-v1", 2);
        let events = open(&mut f, &mut client, root, b"events", 0);
        let ack = open(&mut f, &mut client, root, b"ack", 1);
        client.read(file, 0, 88).unwrap();
        assert!(matches!(f.reply(&mut client), Reply::Read(b) if b.len()==88 && &b[..4]==b"SP1D"));
        assert_eq!(
            (accounts.sources.used(), accounts.bytes.used()),
            (1, if paired { 5 } else { 3 } * charge)
        );
        Self {
            f,
            height,
            bytes,
            charge,
            destinations: if paired { 4 } else { 2 },
            client,
            file,
            events,
            ack,
            source,
            writer,
            exit,
            offset: 0,
            sequence: 0,
            last: None,
        }
    }

    fn offer(&mut self, n: u64, case: Case) {
        let mut bytes = vec![0; self.bytes];
        pixels::paint(n, &mut bytes);
        if case == Case::Malformed {
            bytes[self.bytes - 4..].copy_from_slice(&[255, 0, 0, 0]);
        }
        self.source.write_all_at(&bytes, 0).unwrap();
        let mut offer = first();
        offer[..4].copy_from_slice(b"SP1O");
        for offset in [100, 124] {
            offer[offset..offset + 4].copy_from_slice(&self.height.to_le_bytes());
        }
        offer[32..40].copy_from_slice(&n.to_le_bytes());
        let id = if case == Case::Generation { n - 1 } else { n };
        offer[40..48].copy_from_slice(&id.to_le_bytes());
        if case == Case::Topology {
            offer[88..96].copy_from_slice(&(TOPOLOGY - 1).to_le_bytes());
        }
        self.client.write(self.file, 0, &offer).unwrap();
        let reply = self.f.reply(&mut self.client);
        if matches!(case, Case::Generation | Case::Topology) {
            assert!(matches!(
                reply,
                Reply::Error(sophia_9p_client::records::Errno::ESTALE)
            ));
        } else {
            assert!(matches!(reply, Reply::Write(128)), "offer {n}: {reply:?}");
        }
        self.quiet();
    }

    fn quiet(&self) {
        let files = self.f.wire.export();
        assert!(files.transfer_interest().is_none());
        assert_eq!(files.journal().size(), self.offset);
        assert_eq!(files.journal().records(), 0);
    }

    fn event(&mut self, size: u32) -> Vec<u8> {
        assert!(self.f.wire.export().journal().size() >= self.offset + u64::from(size));
        self.client.read(self.events, self.offset, size).unwrap();
        let Reply::Read(b) = self.f.reply(&mut self.client) else {
            panic!("missing record")
        };
        assert_eq!(b.len(), size as usize);
        self.offset += u64::from(size);
        self.sequence += 1;
        let ack = encode_shell_file_ack(ShellFileAck {
            connection_epoch: 1,
            sequence: self.sequence,
        })
        .unwrap();
        self.client.write(self.ack, 0, &ack).unwrap();
        assert!(matches!(self.f.reply(&mut self.client), Reply::Write(16)));
        b
    }

    fn loan(&mut self, n: u64, magic: &[u8; 4], reason: ContentReason) {
        let b = self.event(96);
        assert_eq!(&b[..4], magic);
        assert_eq!(b[4..8], 96u32.to_le_bytes());
        let fields: Vec<_> = b[8..64]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| u64::from_le_bytes(*v))
            .collect();
        assert_eq!(fields, [1, 2, 17, self.sequence, n, n, 1]);
        if magic == b"SP1Q" {
            assert_eq!(b[64..76], first()[112..124]);
            assert_eq!(b[76..80], self.height.to_le_bytes());
            assert_eq!(b[80..88], (self.bytes as u64).to_le_bytes());
        } else {
            assert_eq!(b[64..88], [0; 24]);
        }
        assert_eq!(b[88..], (reason as u64).to_le_bytes());
    }

    fn terminal(&mut self, n: u64, reason: ContentReason) {
        let bytes = self.event(88);
        let header = decode_shell_file_record_at_revision(&bytes, ShellFileClass::Event, 8)
            .unwrap()
            .header;
        assert_eq!(
            (header.connection_epoch, header.sequence),
            (1, self.sequence)
        );
        let status = decode_shell_file_resource_status(&bytes).unwrap();
        assert_eq!(status.transaction.raw(), n);
        let ShellContentRecord::ResourceStatus(s) = status.record else {
            panic!()
        };
        assert_eq!(
            (s.grant, s.resource, s.reason),
            (GRANT, resource(n), reason as u16)
        );
        let expected = if reason == ContentReason::None {
            (2, self.bytes as u64)
        } else {
            (4, 0)
        };
        assert_eq!((s.status, s.admitted_bytes), expected);
        self.loan(n, b"SP1R", reason);
        self.quiet();
    }

    fn release_previous(&mut self) {
        let Some((n, lease)) = self.last.take() else {
            return;
        };
        pixels::check_pixels(n, self.height, lease.cpu_bytes().unwrap()).unwrap();
        drop(lease);
        let store = self.f.store.as_mut().unwrap();
        store.collect();
        let event = store.take_event().unwrap();
        assert_eq!(event.transaction.raw(), 10000 + n);
        assert!(
            matches!(event.record,ShellContentRecord::ResourceReleased(r) if r.resource==resource(n))
        );
        store.confirm_isb_release(resource(n)).unwrap();
        assert!(store.pending_event().is_none());
    }

    fn visit(&mut self, n: u64, case: Case) {
        self.offer(n, case);
        match case {
            Case::Generation | Case::Topology => return,
            Case::Cancel => {
                let files = self.f.wire.export_mut();
                let store = &mut self.f.store;
                assert_eq!(
                    files.cancel_waiting(0, n - 1, store.as_mut()),
                    Err(Errno::ESTALE)
                );
                files.cancel_waiting(0, n, store.as_mut()).unwrap();
                assert_eq!(
                    files.cancel_waiting(0, n, store.as_mut()),
                    Err(Errno::ESTALE)
                );
                self.terminal(n, ContentReason::Cancelled);
                return;
            }
            Case::Expired => {
                let pid = self.exit.pid();
                kill_process(Pid::from_raw(pid as i32).unwrap(), Signal::STOP).unwrap();
                let end = Instant::now() + WAIT;
                while !std::fs::read_to_string(format!("/proc/{pid}/status"))
                    .unwrap()
                    .lines()
                    .any(|s| s.starts_with("State:\tT"))
                {
                    assert!(Instant::now() < end);
                    std::thread::yield_now();
                }
            }
            _ => {}
        }
        assert_eq!(
            self.f.visit(TOPOLOGY, Instant::now()),
            Ok(Some(Step::Progress))
        );
        self.loan(n, b"SP1Q", ContentReason::None);
        let (_, deadline) = self.f.wire.export().transfer_interest().unwrap();
        let outcome = loop {
            let now = Instant::now();
            assert!(now < deadline);
            let stamp = if case == Case::Expired { deadline } else { now };
            let result = self.f.visit(TOPOLOGY, stamp);
            if result != Ok(Some(Step::Waiting)) {
                break result;
            }
            std::thread::yield_now();
        };
        if matches!(case, Case::Malformed | Case::Expired) {
            assert_eq!(outcome, Err(Errno::EIO));
            let fault = self.f.faults.as_ref().unwrap().try_recv().unwrap();
            let (cause, reason) = if case == Case::Malformed {
                (Failure::Format, ContentReason::Malformed)
            } else {
                (Failure::Deadline, ContentReason::Timeout)
            };
            assert_eq!((fault.number, fault.cause), (n, cause));
            assert!(!self.f.wire.export().disclose_transfer());
            let store = self.f.store.as_mut().unwrap();
            assert!(store.lease(GRANT, resource(n)).is_err());
            let abort = store.take_event().unwrap();
            assert_eq!(abort.transaction.raw(), n);
            assert!(
                matches!(abort.record,ShellContentRecord::ResourceStatus(s) if s.resource==resource(n) && s.status==3 && s.reason==reason as u16 && s.admitted_bytes==0)
            );
            self.quiet();
            return;
        }
        assert_eq!(outcome, Ok(Some(Step::Complete)));
        self.terminal(n, ContentReason::None);
        self.release_previous();
        let store = self.f.store.as_mut().unwrap();
        let resource = resource(n);
        let lease = store.lease(GRANT, resource).unwrap();
        store
            .retire(
                TransactionId::from_raw(10000 + n),
                &ContentResourceRetire {
                    grant: GRANT,
                    resource,
                },
            )
            .unwrap();
        assert!(store.pending_event().is_none());
        self.last = Some((n, lease));
    }

    fn drain(mut self, accounts: &PanelBudget, events: u64) -> Writer {
        use sophia_protocol::pixel_ring::RingRefusedReason::LimitReached;
        assert_eq!(self.sequence, events);
        self.quiet();
        self.release_previous();
        drop(self.f);
        let until = Instant::now() + WAIT;
        while !self.exit.reaped() || accounts.bytes.used() != self.charge {
            assert!(Instant::now() < until);
            accounts.bytes.check_disposals();
            std::thread::yield_now();
        }
        // The destinations are gone, but the producer receipt is not.
        // A replacement still needs both a byte and a source allowance.
        assert_eq!(
            accounts.sources.used(),
            1,
            "source refunded before retirement"
        );
        self.source.write_all_at(&[0; 4], 0).unwrap();
        assert_eq!(accounts.sources.reserve(1).err(), Some(LimitReached));
        assert_eq!(
            accounts
                .bytes
                .reserve(self.destinations * self.charge + 1)
                .err(),
            Some(LimitReached)
        );
        drop(self.source);
        self.writer
    }

    fn finish(self, accounts: &PanelBudget, events: u64) -> u64 {
        self.drain(accounts, events).retired();
        accounts.bytes.check_disposals();
        assert_eq!((accounts.bytes.used(), accounts.sources.used()), (0, 0));
        assert_eq!(accounts.bytes.take_disposal_fault(), None);
        events
    }
}

#[test]
#[ignore = "requires stock disposable Linux intake guest"]
fn mixed_loans() {
    let _slot = resident_test_slot();
    let mut records = 0;
    let mut reaped = 0;
    let mut outcomes = [0; 6];
    let accounts = PanelBudget {
        bytes: ImageBudget::new(3 * 188416),
        sources: ImageBudget::new(1),
    };
    // Two issued failures consume their channels. Every fresh channel
    // must fit the very same three-image budget after cleanup.
    for base in (0..960).step_by(12) {
        for (from, to, events) in [(1, 4, 7), (5, 9, 10), (10, 12, 8)] {
            let mut trial = Trial::new(&accounts, 24);
            for n in base + from..=base + to {
                let case = Case::mixed(n);
                trial.visit(n, case);
                outcomes[case as usize] += 1;
            }
            records += trial.finish(&accounts, events);
            reaped += 1;
        }
    }
    assert_eq!(outcomes, [560, 80, 80, 80, 80, 80]);
    let [
        accepted,
        generation,
        topology,
        malformed,
        expired,
        cancelled,
    ] = outcomes;
    let attempts = outcomes.iter().sum::<usize>();
    println!(
        "\npull mixed attempts={attempts} accepted={accepted} stale_generation={generation} stale_topology={topology} malformed={malformed} expired={expired} cancelled={cancelled} reaped={reaped} records={records} final=0"
    );
    for height in [24, 512] {
        let accounts = PanelBudget {
            bytes: ImageBudget::new(3 * (1920 * height as u64 * 4 + 4096)),
            sources: ImageBudget::new(1),
        };
        let mut trial = Trial::new(&accounts, height);
        for n in 1..=120 {
            trial.visit(n, Case::Accept);
        }
        let events = trial.finish(&accounts, 360);
        println!("pull exact height={height} frames=120 events={events} final=0");
    }

    // No release proof. A missing receipt consumes capacity permanently,
    // even after the source file and every local image have gone away.
    use sophia_protocol::pixel_ring::RingRefusedReason::LimitPermanent;
    let mut lost = Trial::new(&accounts, 24);
    lost.visit(1, Case::Accept);
    drop(lost.drain(&accounts, 3));
    assert_eq!(accounts.bytes.used(), 188416);
    assert_eq!(accounts.sources.used(), 1);
    assert_eq!(accounts.sources.reserve(1).err(), Some(LimitPermanent));
    assert_eq!(
        accounts.bytes.reserve(2 * 188416 + 1).err(),
        Some(LimitPermanent)
    );
    println!("pull lost source=1 bytes=188416 replacement=permanently-refused");
}

#[cfg(feature = "native-pixel-pull")]
#[test]
#[ignore = "requires the installed intake helper in an isolated Linux root"]
fn paired_reader_stall_expires_on_the_owner_clock_without_socket_interest() {
    let _slot = resident_test_slot();
    let accounts = PanelBudget {
        bytes: ImageBudget::new(5 * 188416),
        sources: ImageBudget::new(1),
    };
    let mut trial = Trial::with_profile(&accounts, 24, true);
    trial.visit(1, Case::Accept);
    let old = trial.last.take().unwrap();
    trial.visit(2, Case::Accept);
    let before = Instant::now();
    trial.offer(3, Case::Accept);
    let end = trial.f.wire.export().transfer_deadline().unwrap();
    assert!(end >= before + Duration::from_secs(2));
    assert!(end <= Instant::now() + Duration::from_secs(2));
    let near = end - Duration::from_nanos(1);
    assert_eq!(trial.f.visit(TOPOLOGY, near), Ok(Some(Step::Waiting)));
    trial.quiet();
    assert!(trial.f.wire.authentication_wait(near) <= Duration::from_nanos(1));
    assert_eq!(trial.f.visit(TOPOLOGY, end), Ok(None));
    trial.terminal(3, ContentReason::Cancelled);
    assert!(trial.f.wire.export().transfer_deadline().is_none());
    // Both leases have been held through cancellation. Their pixels must
    // survive. Releasing either gives the bar a reusable destination.
    let current = trial.last.replace(old);
    trial.release_previous();
    trial.last = current;
    trial.visit(4, Case::Accept);
    trial.finish(&accounts, 11);
}

#[cfg(feature = "native-pixel-pull")]
#[path = "paired_withdrawal.rs"]
mod paired_withdrawal;
