//! One provider and its readers over their real file exports, without a
//! transport. Rules that need a chosen time are in `service_state.rs`.
use std::time::{Duration, Instant};

use sophia_9p::connection::ConnectionId;
use sophia_9p::export::*;
use sophia_9p::{Errno, OpenFlags, ReadOutcome};
use sophia_protocol::service_files::ServiceState::{Available, Unsupported, Waiting};
use sophia_protocol::service_files::*;
use sophia_runtime::service_files::{ServiceFileNode as Node, *};

const EBUSY: Errno = Errno(16);
const READ: OpenFlags = OpenFlags(0);
const WRITE: OpenFlags = OpenFlags(1);
const BOTH: OpenFlags = OpenFlags(2);

fn facts(busy: u16) -> ServiceState<SystemFacts> {
    Available(SystemFacts {
        cpu_busy_permille: Some(busy),
        ..SystemFacts::default()
    })
}

/// A client that reads its journal in order and remembers where it is.
struct Peer {
    export: ServiceFileExport,
    epoch: u64,
    offset: u64,
    submission: u64,
}

impl Peer {
    fn new(service: &SystemService, qids: &ServiceFileQids, epoch: u64, reader: bool) -> Self {
        let profile = if reader {
            ServiceProfile::Reader
        } else {
            ServiceProfile::Provider(ServiceId::System)
        };
        let mut export = ServiceFileExport::new(
            epoch,
            profile,
            ServiceFileLimits::default(),
            service.clone(),
            qids.clone(),
        )
        .unwrap();
        export.bind_connection(ConnectionId(epoch)).unwrap();
        export
            .attach(&AttachContext {
                connection: ConnectionId(epoch),
                peer: None,
                uname: b"",
                aname: b"",
                n_uname: 0,
            })
            .unwrap();
        Self {
            export,
            epoch,
            offset: 0,
            submission: 0,
        }
    }

    fn read(&mut self, node: Node) -> Result<Vec<u8>, Errno> {
        let mut handle = self.export.open(&node, READ)?;
        let result = self.export.read(&node, &mut handle, 0, 4096);
        self.export.release(node, Some(handle));
        match result? {
            ReadOutcome::Ready(bytes) => Ok(bytes),
            ReadOutcome::Pending => panic!("{node:?} pending"),
        }
    }

    fn control(&mut self, node: Node, bytes: &[u8]) -> Result<u32, Errno> {
        let mut handle = self.export.open(&node, WRITE)?;
        let result = self.export.write(&node, &mut handle, 0, bytes);
        self.export.release(node, Some(handle));
        result
    }

    fn stage(&mut self, id: u64, value: ServiceFileCandidate) -> (ServiceFileHandle, [u8; 24]) {
        let bytes = encode_service_file_candidate(self.epoch, id, value).unwrap();
        let mut handle = self.export.open(&Node::Transaction, BOTH).unwrap();
        self.export
            .write(&Node::Transaction, &mut handle, 0, &bytes)
            .unwrap();
        let submit = ServiceFileSubmit {
            connection_epoch: self.epoch,
            submission_id: id,
            candidate_bytes: bytes.len() as u32,
        };
        (handle, submit.encode().unwrap())
    }

    fn submit(&mut self, value: ServiceFileCandidate) -> Result<u32, Errno> {
        self.submission += 1;
        let (handle, control) = self.stage(self.submission, value);
        let result = self.control(Node::Submit, &control);
        self.export.release(Node::Transaction, Some(handle));
        result
    }

    fn snapshot(
        &mut self,
        generation: u64,
        state: ServiceState<SystemFacts>,
    ) -> Result<u32, Errno> {
        self.submit(ServiceFileCandidate::SystemSnapshot {
            demand_generation: generation,
            state,
        })
    }

    /// Read every new event, without acknowledging any.
    fn events(&mut self) -> Vec<(u64, ServiceFileEvent)> {
        self.export.advance(Instant::now()).unwrap();
        let mut handle = self.export.open(&Node::Events, READ).unwrap();
        let mut events = Vec::new();
        while let ReadOutcome::Ready(bytes) = self
            .export
            .read(&Node::Events, &mut handle, self.offset, 4096)
            .unwrap()
        {
            let mut rest = &bytes[..];
            while !rest.is_empty() {
                let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
                let (header, event) = decode_service_file_event(&rest[..size]).unwrap();
                events.push((header.sequence, event));
                rest = &rest[size..];
            }
            self.offset += bytes.len() as u64;
        }
        self.export.release(Node::Events, Some(handle));
        events
    }

    fn acknowledge(&mut self, sequence: u64) -> Result<u32, Errno> {
        let ack = ServiceFileAck {
            connection_epoch: self.epoch,
            sequence,
        };
        self.control(Node::Ack, &ack.encode().unwrap())
    }

    /// Read and acknowledge until nothing more arrives.
    fn drain(&mut self) -> Vec<ServiceFileEvent> {
        let mut all = Vec::new();
        loop {
            let events = self.events();
            let Some((last, _)) = events.last() else {
                return all;
            };
            self.acknowledge(*last).unwrap();
            all.extend(events.into_iter().map(|(_, event)| event));
        }
    }

    fn negotiate(&mut self) -> Vec<ServiceFileEvent> {
        self.submit(ServiceFileCandidate::Negotiate {
            minimum_revision: 1,
            maximum_revision: 1,
        })
        .unwrap();
        self.drain()
    }

    fn system(&mut self) -> Result<(u64, ServiceState<SystemFacts>), Errno> {
        let bytes = self.read(Node::System)?;
        match decode_service_file_object(&bytes).unwrap() {
            (_, ServiceFileObject::System { generation, state }) => Ok((generation, state)),
            other => panic!("{other:?}"),
        }
    }

    fn entries(&mut self) -> Vec<String> {
        let mut handle = self.export.open(&Node::Root, READ).unwrap();
        let mut names = Vec::new();
        let mut cookie = 0;
        // Two at a time, so that resuming a listing is covered too.
        loop {
            let page = self
                .export
                .readdir(&Node::Root, &mut handle, cookie, 2)
                .unwrap();
            let Some(last) = page.last() else {
                return names;
            };
            cookie = last.next;
            names.extend(
                page.iter()
                    .map(|e| String::from_utf8(e.name.clone()).unwrap()),
            );
        }
    }
}

struct Pair {
    service: SystemService,
    qids: ServiceFileQids,
    provider: Peer,
    reader: Peer,
}

/// A provider and one reader, negotiated and with nothing left to read.
fn pair() -> Pair {
    let service = SystemService::new(false);
    let qids = ServiceFileQids::default();
    let mut provider = Peer::new(&service, &qids, 1, false);
    let mut reader = Peer::new(&service, &qids, 2, true);
    provider.negotiate();
    reader.negotiate();
    let demand = provider.drain();
    assert_eq!(
        demand,
        [ServiceFileEvent::Demand {
            generation: 2,
            active: true
        }]
    );
    Pair {
        service,
        qids,
        provider,
        reader,
    }
}

#[test]
fn each_profile_sees_only_its_own_files() {
    let service = SystemService::new(false);
    let qids = ServiceFileQids::default();
    let mut provider = Peer::new(&service, &qids, 1, false);
    let mut reader = Peer::new(&service, &qids, 2, true);
    let common = ["api", "limits", "events", "transaction", "submit", "ack"];
    assert_eq!(provider.entries(), [&common[..], &["status"]].concat());
    assert_eq!(
        reader.entries(),
        [&common[..], &["system", "status"]].concat()
    );
    for name in [&b"system"[..], b"battery"] {
        assert_eq!(
            provider.export.lookup(&Node::Root, WalkName::Child(name)),
            Err(Errno::ENOENT)
        );
    }
    assert_eq!(
        provider.export.open(&Node::System, READ).err(),
        Some(Errno::EACCES)
    );
    assert_eq!(
        provider.read(Node::Api).unwrap(),
        b"sophia-service-files version=1 role=provider epoch=1 fd_transfer=none\n"
    );
    assert_eq!(
        reader.read(Node::Status).unwrap(),
        b"sophia-service-status version=1 epoch=2 selected=none journal_records=0 journal_bytes=0\n"
    );
    let limits = reader.read(Node::Limits).unwrap();
    assert!(decode_service_file_object(&limits).is_ok());
}

#[test]
fn negotiation_reports_the_fixed_profile_and_starts_each_side() {
    let service = SystemService::new(false);
    let qids = ServiceFileQids::default();
    let mut provider = Peer::new(&service, &qids, 1, false);
    let mut reader = Peer::new(&service, &qids, 2, true);
    assert_eq!(reader.system(), Err(Errno::EACCES), "not negotiated");
    assert!(matches!(
        provider.negotiate()[..],
        [
            ServiceFileEvent::Submitted { .. },
            ServiceFileEvent::Negotiated(ServiceProfile::Provider(ServiceId::System)),
            ServiceFileEvent::Demand {
                generation: 1,
                active: false
            }
        ]
    ));
    assert!(matches!(
        reader.negotiate()[..],
        [
            ServiceFileEvent::Submitted { .. },
            ServiceFileEvent::Negotiated(ServiceProfile::Reader),
            ServiceFileEvent::SystemPublished { generation: 1, .. }
        ]
    ));
    assert_eq!(reader.system(), Ok((1, Waiting)));
}

#[test]
fn an_unsupported_revision_is_refused_and_then_ends_the_connection() {
    let service = SystemService::new(false);
    for (epoch, (minimum_revision, maximum_revision)) in
        [(2, 3), (0, 0), (1, 0)].into_iter().enumerate()
    {
        let mut reader = Peer::new(
            &service,
            &ServiceFileQids::default(),
            epoch as u64 + 1,
            true,
        );
        reader
            .submit(ServiceFileCandidate::Negotiate {
                minimum_revision,
                maximum_revision,
            })
            .unwrap();
        assert_eq!(service.state().readers(), 0);
        let events = reader.events();
        assert!(matches!(events[1].1, ServiceFileEvent::Refused));
        assert_eq!(
            reader.export.open(&Node::Transaction, BOTH).err(),
            Some(Errno::EACCES)
        );
        reader.acknowledge(events[1].0).unwrap();
        assert!(reader.export.is_revoked());
        assert_eq!(reader.read(Node::Api), Err(Errno::ESTALE));
    }
}

#[test]
fn an_accepted_snapshot_is_open_to_readers_at_once() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    // Before any announcement has been journalled for the reader.
    assert_eq!(p.reader.system(), Ok((2, facts(250))));
    assert!(matches!(
        p.reader.drain()[..],
        [ServiceFileEvent::SystemPublished { generation: 2, .. }]
    ));
}

#[test]
fn an_announcement_names_the_object_that_open_returns() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    let [(_, ServiceFileEvent::SystemPublished { qid_path, .. })] = p.reader.events()[..] else {
        panic!("one announcement");
    };
    let handle = p.reader.export.open(&Node::System, READ).unwrap();
    let entry = p.reader.export.describe(&Node::System, Some(&handle));
    assert_eq!((entry.qid_path, entry.size), (qid_path, 88));
    assert_eq!(p.reader.export.open(&Node::System, READ).err(), Some(EBUSY));
}

#[test]
fn a_slow_reader_skips_to_the_newest_state_and_keeps_its_pin() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    let events = p.reader.events();
    assert_eq!(events.len(), 1);
    let mut pin = p.reader.export.open(&Node::System, READ).unwrap();

    // Three changes while the announcement is unacknowledged.
    let later = Instant::now() + Duration::from_secs(1);
    p.service.state().submit(1, 2, facts(260), later).unwrap();
    p.service
        .state()
        .submit(1, 2, facts(270), later + Duration::from_secs(1))
        .unwrap();
    p.service.state().provider_ended(1);
    assert!(p.reader.events().is_empty(), "one announcement at a time");

    // The pin still reads what it opened. A new open cannot reach it.
    let ReadOutcome::Ready(bytes) = p
        .reader
        .export
        .read(&Node::System, &mut pin, 0, 4096)
        .unwrap()
    else {
        panic!("pending");
    };
    assert_eq!(
        decode_service_file_object(&bytes).unwrap().1,
        ServiceFileObject::System {
            generation: 2,
            state: facts(250)
        }
    );
    p.reader.export.release(Node::System, Some(pin));
    let (generation, state) = p.reader.system().unwrap();
    assert_eq!(state, Waiting);

    p.reader.acknowledge(events[0].0).unwrap();
    let next = p.reader.drain();
    let [
        ServiceFileEvent::SystemPublished {
            generation: announced,
            ..
        },
    ] = next[..]
    else {
        panic!("{next:?}");
    };
    assert_eq!(announced, generation);
}

#[test]
fn an_exact_repeat_is_accepted_without_effect_even_after_demand_ends() {
    let mut p = pair();
    let value = ServiceFileCandidate::SystemSnapshot {
        demand_generation: 2,
        state: facts(250),
    };
    let (handle, control) = p.provider.stage(9, value);
    p.provider.control(Node::Submit, &control).unwrap();
    p.service.state().set_locked(true, Instant::now());
    let before = p.service.state().current();
    p.provider.control(Node::Submit, &control).unwrap();
    assert_eq!(p.service.state().current(), before);
    p.provider.export.release(Node::Transaction, Some(handle));

    let receipts = |events: &[ServiceFileEvent]| {
        events
            .iter()
            .filter(|event| matches!(event, ServiceFileEvent::Submitted { .. }))
            .count()
    };
    assert_eq!(receipts(&p.provider.drain()), 1);

    // The identity is spent: neither other bytes nor an older one may use it.
    for (id, error) in [(9, Errno::EINVAL), (8, Errno::ESTALE)] {
        let other = ServiceFileCandidate::SystemSnapshot {
            demand_generation: 2,
            state: facts(251),
        };
        let (handle, control) = p.provider.stage(id, other);
        assert_eq!(p.provider.control(Node::Submit, &control), Err(error));
        p.provider.export.release(Node::Transaction, Some(handle));
    }
}

#[test]
fn a_refused_candidate_leaves_no_receipt_and_spends_no_identity() {
    let mut p = pair();
    let before = p.service.state().current();
    assert_eq!(p.provider.snapshot(1, facts(1)), Err(Errno::ESTALE));
    assert_eq!(p.service.state().current(), before);
    assert!(p.provider.drain().is_empty());
    p.provider.submission -= 1;
    p.provider.snapshot(2, facts(1)).unwrap();
    p.provider.drain();
    assert_eq!(
        p.provider.snapshot(2, facts(2)),
        Err(Errno::EAGAIN),
        "too soon"
    );
    assert!(p.provider.drain().is_empty());
}

#[test]
fn a_reader_cannot_publish_and_nobody_can_before_negotiation() {
    let mut p = pair();
    assert_eq!(p.reader.snapshot(2, facts(1)), Err(Errno::EACCES));
    let mut early = Peer::new(&p.service, &p.qids, 3, false);
    assert_eq!(early.snapshot(2, facts(1)), Err(Errno::EACCES));
    assert_eq!(p.reader.system(), Ok((1, Waiting)));
}

#[test]
fn a_lock_hides_the_service_and_ends_demand() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    p.provider.drain();
    p.reader.drain();
    p.service.state().set_locked(true, Instant::now());
    assert_eq!(p.reader.system(), Err(Errno::EAGAIN));
    assert!(p.reader.drain().is_empty());
    assert_eq!(
        p.provider.drain(),
        [ServiceFileEvent::Demand {
            generation: 3,
            active: false
        }]
    );

    // Negotiation works during a lock. Its first announcement waits.
    let mut late = Peer::new(&p.service, &p.qids, 3, true);
    assert_eq!(late.negotiate().len(), 2);
    assert_eq!(late.system(), Err(Errno::EAGAIN));

    p.service.state().set_locked(false, Instant::now());
    for reader in [&mut p.reader, &mut late] {
        assert!(matches!(
            reader.drain()[..],
            [ServiceFileEvent::SystemPublished { .. }]
        ));
        assert_eq!(reader.system().unwrap().1, Waiting);
    }
    assert_eq!(
        p.provider.drain(),
        [ServiceFileEvent::Demand {
            generation: 4,
            active: true
        }]
    );
}

#[test]
fn unsupported_reaches_readers_and_stops_demand() {
    let mut p = pair();
    p.provider.snapshot(2, Unsupported).unwrap();
    assert!(matches!(
        p.provider.drain()[..],
        [
            ServiceFileEvent::Submitted { .. },
            ServiceFileEvent::Demand {
                generation: 3,
                active: false
            }
        ]
    ));
    assert_eq!(p.reader.system().unwrap().1, Unsupported);
}

#[test]
fn a_closed_connection_returns_what_it_lent() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    // A second provider waits for the first to end.
    let mut next = Peer::new(&p.service, &p.qids, 3, false);
    let hello = ServiceFileCandidate::Negotiate {
        minimum_revision: 1,
        maximum_revision: 1,
    };
    assert_eq!(next.submit(hello), Err(Errno::EAGAIN));
    assert!(next.events().is_empty());

    p.provider.export.connection_closed(ConnectionId(99));
    assert_eq!(
        p.reader.system().unwrap().1,
        facts(250),
        "not its connection"
    );
    p.provider.export.connection_closed(ConnectionId(1));
    assert_eq!(p.provider.read(Node::Api), Err(Errno::ESTALE));
    assert_eq!(p.reader.system().unwrap().1, Waiting);
    next.negotiate();
    assert!(p.service.state().demand().unwrap().active);

    drop(p.reader);
    assert_eq!(p.service.state().readers(), 0);
    assert!(!p.service.state().demand().unwrap().active);
    // Dropping the old export again must not end its replacement.
    drop(p.provider);
    assert!(p.service.state().demand().is_some());
}

#[test]
fn a_reader_that_stops_acknowledging_is_ended_alone() {
    let mut p = pair();
    let mut other = Peer::new(&p.service, &p.qids, 3, true);
    other.negotiate();
    p.provider.snapshot(2, facts(250)).unwrap();
    let start = Instant::now();
    p.reader.export.advance(start).unwrap();
    let wait = p.reader.export.wait(start, Duration::from_secs(60));
    assert!(wait <= Duration::from_secs(2), "{wait:?}");
    p.reader
        .export
        .advance(start + Duration::from_secs(2))
        .unwrap();
    assert!(p.reader.export.is_revoked());
    assert_eq!(p.service.state().readers(), 1);
    assert_eq!(other.system().unwrap().1, facts(250));
    assert!(p.service.state().demand().unwrap().active);
}

#[test]
fn an_acknowledgement_needs_every_byte_read_but_not_the_object() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    p.reader.export.advance(Instant::now()).unwrap();
    // The announcement follows Submitted, Negotiated and the first object.
    assert_eq!(p.reader.acknowledge(4), Err(Errno::EAGAIN));
    let events = p.reader.events();
    assert_eq!(events[0].0, 4);
    assert_eq!(p.reader.acknowledge(5), Err(Errno::EINVAL));
    p.reader.acknowledge(4).unwrap();
    p.reader.acknowledge(4).unwrap();
}

#[test]
fn malformed_and_misaddressed_controls_are_refused() {
    let mut p = pair();
    let value = ServiceFileCandidate::SystemSnapshot {
        demand_generation: 2,
        state: facts(250),
    };
    let (handle, control) = p.provider.stage(5, value);
    for (at, change, error) in [
        (0, 9, Errno::ESTALE),   // another epoch
        (8, 6, Errno::EINVAL),   // another submission
        (16, 87, Errno::EINVAL), // another length
        (20, 1, Errno::EINVAL),  // reserved
    ] {
        let mut bad = control;
        bad[at] = change;
        assert_eq!(
            p.provider.control(Node::Submit, &bad),
            Err(error),
            "byte {at}"
        );
    }
    assert_eq!(
        p.provider.control(Node::Submit, &control[..23]),
        Err(Errno::EINVAL)
    );
    p.provider.control(Node::Submit, &control).unwrap();
    p.provider.export.release(Node::Transaction, Some(handle));
    // The next transaction waits for the receipt's acknowledgement.
    assert_eq!(
        p.provider.export.open(&Node::Transaction, BOTH).err(),
        Some(EBUSY)
    );
}
