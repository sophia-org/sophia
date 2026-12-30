//! One provider and its readers over their real file exports, without a
//! transport. Rules that need a chosen time are in `service_state.rs`.
use std::time::{Duration, Instant};

use sophia_9p::connection::ConnectionId;
use sophia_9p::export::*;
use sophia_9p::{Errno, OpenFlags, ReadOutcome};
use sophia_protocol::service_files::ServiceState::{Available, Unsupported, Waiting};
use sophia_protocol::service_files::*;
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};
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

fn reads(services: &[ServiceId]) -> ServiceAccess {
    ServiceAccess::Reader {
        services: services.to_vec(),
        actions: Vec::new(),
    }
}

/// A client that reads its journal in order and remembers where it is.
struct Peer {
    export: ServiceFileExport,
    epoch: u64,
    offset: u64,
    submission: u64,
}

impl Peer {
    fn new(service: &HostServices, epoch: u64, reader: bool) -> Self {
        let access = if reader {
            reads(&[ServiceId::System])
        } else {
            ServiceAccess::Provider(ServiceId::System)
        };
        Self::with(service, epoch, access)
    }

    fn with(service: &HostServices, epoch: u64, access: ServiceAccess) -> Self {
        let mut export =
            ServiceFileExport::new(&access, ServiceFileLimits::default(), service.clone()).unwrap();
        let context = AttachContext {
            connection: ConnectionId(epoch),
            peer: None,
            uname: b"service",
            aname: b"",
            n_uname: 0,
        };
        assert_eq!(export.attach(&context).err(), Some(Errno::EACCES));
        export
            .prepare_authenticated_root(&context)
            .unwrap()
            .publish();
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
        self.negotiate_up_to(1)
    }

    fn negotiate_up_to(&mut self, maximum_revision: u16) -> Vec<ServiceFileEvent> {
        self.submit(ServiceFileCandidate::Negotiate {
            minimum_revision: 1,
            maximum_revision,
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
    service: HostServices,
    provider: Peer,
    reader: Peer,
}

/// A provider and one reader, negotiated and with nothing left to read.
fn pair() -> Pair {
    let service = HostServices::new(false);
    let mut provider = Peer::new(&service, 1, false);
    let mut reader = Peer::new(&service, 2, true);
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
        provider,
        reader,
    }
}

#[test]
fn each_profile_sees_only_its_own_files() {
    let service = HostServices::new(false);
    let mut provider = Peer::new(&service, 1, false);
    let mut reader = Peer::new(&service, 2, true);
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
    let service = HostServices::new(false);
    let mut provider = Peer::new(&service, 1, false);
    let mut reader = Peer::new(&service, 2, true);
    assert_eq!(reader.system(), Err(Errno::EACCES), "not negotiated");
    assert!(matches!(
        provider.negotiate()[..],
        [
            ServiceFileEvent::Submitted { .. },
            ServiceFileEvent::Negotiated {
                revision: 1,
                profile: ServiceProfile::Provider(ServiceId::System)
            },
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
            ServiceFileEvent::Negotiated {
                revision: 1,
                profile: ServiceProfile::Reader
            },
            ServiceFileEvent::ObjectPublished { generation: 1, .. }
        ]
    ));
    assert_eq!(reader.system(), Ok((1, Waiting)));
}

#[test]
fn an_unsupported_revision_is_refused_and_then_ends_the_connection() {
    let service = HostServices::new(false);
    let newer = SERVICE_FILE_REVISION + 1;
    for (epoch, (minimum_revision, maximum_revision)) in
        [(newer, newer + 1), (0, 0), (1, 0)].into_iter().enumerate()
    {
        let mut reader = Peer::new(&service, epoch as u64 + 1, true);
        reader
            .submit(ServiceFileCandidate::Negotiate {
                minimum_revision,
                maximum_revision,
            })
            .unwrap();
        assert_eq!(service.state().system.readers(), 0);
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
        [ServiceFileEvent::ObjectPublished { generation: 2, .. }]
    ));
}

#[test]
fn an_announcement_names_the_object_that_open_returns() {
    let mut p = pair();
    p.provider.snapshot(2, facts(250)).unwrap();
    let [(_, ServiceFileEvent::ObjectPublished { qid_path, .. })] = p.reader.events()[..] else {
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
    p.service
        .state()
        .system
        .submit(1, 2, facts(260), later)
        .unwrap();
    p.service
        .state()
        .system
        .submit(1, 2, facts(270), later + Duration::from_secs(1))
        .unwrap();
    p.service.state().system.provider_ended(1);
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
        ServiceFileEvent::ObjectPublished {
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
    let before = p.service.state().system.current();
    p.provider.control(Node::Submit, &control).unwrap();
    assert_eq!(p.service.state().system.current(), before);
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
    let before = p.service.state().system.current();
    assert_eq!(p.provider.snapshot(1, facts(1)), Err(Errno::ESTALE));
    assert_eq!(p.service.state().system.current(), before);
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
    let mut early = Peer::new(&p.service, 3, false);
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
    let mut late = Peer::new(&p.service, 3, true);
    assert_eq!(late.negotiate().len(), 2);
    assert_eq!(late.system(), Err(Errno::EAGAIN));

    p.service.state().set_locked(false, Instant::now());
    for reader in [&mut p.reader, &mut late] {
        assert!(matches!(
            reader.drain()[..],
            [ServiceFileEvent::ObjectPublished { .. }]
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
    let mut next = Peer::new(&p.service, 3, false);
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
    assert!(p.service.state().system.demand().unwrap().active);

    drop(p.reader);
    assert_eq!(p.service.state().system.readers(), 0);
    assert!(!p.service.state().system.demand().unwrap().active);
    // Dropping the old export again must not end its replacement.
    drop(p.provider);
    assert!(p.service.state().system.demand().is_some());
}

#[test]
fn a_reader_that_stops_acknowledging_is_ended_alone() {
    let mut p = pair();
    let mut other = Peer::new(&p.service, 3, true);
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
    assert_eq!(p.service.state().system.readers(), 1);
    assert_eq!(other.system().unwrap().1, facts(250));
    assert!(p.service.state().system.demand().unwrap().active);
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

const BOTH_SERVICES: [ServiceId; 2] = [ServiceId::System, ServiceId::Battery];

fn charge(permille: u16) -> ServiceState<BatteryFacts> {
    Available(BatteryFacts {
        charge_permille: Some(permille),
        ..BatteryFacts::default()
    })
}

fn battery(peer: &mut Peer) -> Result<ServiceState<BatteryFacts>, Errno> {
    let bytes = peer.read(Node::Battery)?;
    match decode_service_file_object(&bytes).unwrap() {
        (_, ServiceFileObject::Battery { state, .. }) => Ok(state),
        other => panic!("{other:?}"),
    }
}

fn published(events: &[ServiceFileEvent]) -> Vec<ServiceId> {
    let published = |event: &ServiceFileEvent| match event {
        ServiceFileEvent::ObjectPublished { service, .. } => Some(*service),
        _ => None,
    };
    events.iter().filter_map(published).collect()
}

#[test]
fn two_services_keep_their_own_demand_facts_and_failures() {
    let services = HostServices::new(false);
    let mut system = Peer::new(&services, 1, false);
    let mut provider = Peer::with(&services, 2, ServiceAccess::Provider(ServiceId::Battery));
    let mut reader = Peer::with(&services, 3, reads(&BOTH_SERVICES));
    system.negotiate();
    assert!(
        provider
            .negotiate_up_to(9)
            .contains(&ServiceFileEvent::Negotiated {
                revision: 4,
                profile: ServiceProfile::Provider(ServiceId::Battery),
            })
    );
    assert_eq!(published(&reader.negotiate_up_to(2)), BOTH_SERVICES);
    system.drain();
    provider.drain();

    // Each provider answers its own demand, and only for its own service.
    provider
        .submit(ServiceFileCandidate::BatterySnapshot {
            demand_generation: 2,
            state: charge(805),
        })
        .unwrap();
    provider.drain();
    assert_eq!(provider.snapshot(2, facts(1)), Err(Errno::EACCES));
    assert_eq!(published(&reader.drain()), [ServiceId::Battery]);
    assert_eq!(battery(&mut reader), Ok(charge(805)));
    assert_eq!(reader.system().unwrap().1, Waiting);

    // Both files may be open at once, and one provider's end clears one value.
    system.snapshot(2, facts(250)).unwrap();
    let pinned = reader.export.open(&Node::System, READ).unwrap();
    assert_eq!(battery(&mut reader), Ok(charge(805)));
    reader.export.release(Node::System, Some(pinned));
    provider.export.revoke(Instant::now());
    assert_eq!(battery(&mut reader), Ok(Waiting));
    assert_eq!(reader.system().unwrap().1, facts(250));

    services.state().set_locked(true, Instant::now());
    assert_eq!(battery(&mut reader), Err(Errno::EAGAIN));
    assert_eq!(reader.system(), Err(Errno::EAGAIN));
    services.state().set_locked(false, Instant::now());
    reader.export.revoke(Instant::now());
    assert_eq!(services.state().system.readers(), 0);
    assert_eq!(services.state().battery.readers(), 0);
}

#[test]
fn a_reader_sees_only_the_services_it_was_granted() {
    let services = HostServices::new(false);
    for (epoch, granted, name, other) in [
        (1, ServiceId::System, "system", &b"battery"[..]),
        (2, ServiceId::Battery, "battery", b"system"),
    ] {
        let mut reader = Peer::with(&services, epoch, reads(&[granted]));
        assert_eq!(published(&reader.negotiate_up_to(2)), [granted]);
        let entries = reader.entries();
        assert!(entries.iter().any(|entry| entry == name));
        assert_eq!(
            reader.export.lookup(&Node::Root, WalkName::Child(other)),
            Err(Errno::ENOENT)
        );
        let ungranted = match granted {
            ServiceId::System => Node::Battery,
            _ => Node::System,
        };
        assert_eq!(reader.read(ungranted), Err(Errno::EACCES));
    }
}

/// A client written for revision 1 must never receive a record it cannot decode.
#[test]
fn revision_1_has_no_battery() {
    let services = HostServices::new(false);
    let mut reader = Peer::with(&services, 1, reads(&BOTH_SERVICES));
    assert_eq!(published(&reader.negotiate()), [ServiceId::System]);
    assert_eq!(battery(&mut reader), Err(Errno::EACCES));
    assert_eq!(services.state().battery.readers(), 0, "no demand");
    assert_eq!(services.state().system.readers(), 1);
    reader.export.revoke(Instant::now());
    assert_eq!(services.state().system.readers(), 0);

    let mut provider = Peer::with(&services, 2, ServiceAccess::Provider(ServiceId::Battery));
    let offer = ServiceFileCandidate::Negotiate {
        minimum_revision: 1,
        maximum_revision: 1,
    };
    provider.submit(offer).unwrap();
    assert_eq!(provider.events()[1].1, ServiceFileEvent::Refused);
    assert_eq!(services.state().battery.demand(), None);
}

/// Speakers 4 and 5, the second one the default. Only its level can change.
fn speakers(level: u16) -> VolumeFacts {
    let device = |id, name| {
        Some(VolumeDevice {
            id,
            name: VolumeName::new(name).unwrap(),
        })
    };
    let mut facts = VolumeFacts::default();
    facts.output = VolumeEndpoint {
        default_device: Some(5),
        level_permille: Some(level),
        muted: Some(false),
        can_set_level: true,
        can_set_default: true,
        ..facts.output
    };
    facts.output.devices[0] = device(4, "Speakers");
    facts.output.devices[1] = device(5, "Headphones");
    facts
}

fn set(change: VolumeChange, device: u32) -> VolumeAction {
    VolumeAction {
        direction: VolumeDirection::Output,
        device,
        change,
    }
}

const LOUDER: VolumeChange = VolumeChange::Level(600);

struct Volume {
    service: HostServices,
    provider: Peer,
    reader: Peer,
}

fn acts() -> ServiceAccess {
    ServiceAccess::Reader {
        services: vec![ServiceId::Volume],
        actions: vec![ServiceId::Volume],
    }
}

impl Volume {
    fn new() -> Self {
        let service = HostServices::new(false);
        let mut provider = Peer::with(&service, 1, ServiceAccess::Provider(ServiceId::Volume));
        let mut reader = Peer::with(&service, 2, acts());
        provider.negotiate_up_to(3);
        reader.negotiate_up_to(3);
        provider.drain();
        let mut volume = Self {
            service,
            provider,
            reader,
        };
        volume.publish(speakers(400));
        volume
    }

    fn publish(&mut self, facts: VolumeFacts) {
        let demand = self.service.state().demand(ServiceId::Volume).unwrap();
        self.provider.drain();
        let state = Available(facts);
        self.provider
            .submit(ServiceFileCandidate::VolumeSnapshot {
                demand_generation: demand.generation,
                state,
            })
            .unwrap();
        self.provider.drain();
        self.reader.drain();
    }

    fn target(&mut self) -> u64 {
        match decode_service_file_object(&self.reader.read(Node::Volume).unwrap()).unwrap() {
            (
                _,
                ServiceFileObject::Volume {
                    target_generation, ..
                },
            ) => target_generation,
            other => panic!("{other:?}"),
        }
    }

    fn act(&mut self, target: u64, action: VolumeAction) -> Result<u32, Errno> {
        self.reader.submit(ServiceFileCandidate::VolumeAction {
            target_generation: target,
            action,
        })
    }

    /// Everything the provider is asked to do that it has not read before.
    fn asked(&mut self) -> Vec<(u64, VolumeAction)> {
        let asked = |event| match event {
            ServiceFileEvent::Perform { action_id, action } => Some((action_id, action)),
            _ => None,
        };
        self.provider
            .drain()
            .into_iter()
            .filter_map(asked)
            .collect()
    }

    fn answer(&mut self, action_id: u64, outcome: ActionOutcome) -> Result<u32, Errno> {
        self.provider
            .submit(ServiceFileCandidate::ActionOutcome { action_id, outcome })
    }

    /// The results that the reader has not read before.
    fn results(&mut self) -> Vec<(u64, ActionOutcome)> {
        let result = |event| match event {
            ServiceFileEvent::ActionResult {
                submission_id,
                outcome,
            } => Some((submission_id, outcome)),
            _ => None,
        };
        self.reader.drain().into_iter().filter_map(result).collect()
    }
}

#[test]
fn an_action_is_performed_once_and_its_result_reaches_the_reader_once() {
    let mut volume = Volume::new();
    let target = volume.target();
    let action = set(LOUDER, 5);
    volume.act(target, action).unwrap();
    let submission = volume.reader.submission;
    assert_eq!(
        volume.results(),
        [],
        "a receipt says nothing about the host"
    );
    assert_eq!(volume.act(target, action), Err(Errno::EAGAIN));

    let asked = volume.asked();
    assert_eq!(asked, [(asked[0].0, action)]);
    assert_eq!(volume.asked(), []);
    let id = asked[0].0;
    assert_eq!(
        volume.answer(id + 1, ActionOutcome::Done),
        Err(Errno::ESTALE)
    );
    volume.answer(id, ActionOutcome::Done).unwrap();
    volume.provider.drain();
    assert_eq!(volume.answer(id, ActionOutcome::Failed), Err(Errno::ESTALE));
    assert_eq!(volume.results(), [(submission, ActionOutcome::Done)]);
    assert_eq!(volume.results(), []);

    // The next action has an identity of its own.
    volume.act(target, set(VolumeChange::Default, 4)).unwrap();
    assert_ne!(volume.asked()[0].0, id);
}

#[test]
fn each_refusal_comes_in_the_order_of_the_contract() {
    let mut volume = Volume::new();
    let target = volume.target();
    for (action, error) in [
        (set(LOUDER, 4), Errno::EINVAL),
        (set(LOUDER, 9), Errno::EINVAL),
        (set(VolumeChange::Default, 9), Errno::EINVAL),
        (set(VolumeChange::Muted(true), 5), Errno::EINVAL),
        (
            VolumeAction {
                direction: VolumeDirection::Input,
                ..set(LOUDER, 5)
            },
            Errno::EINVAL,
        ),
    ] {
        assert_eq!(volume.act(target, action), Err(error), "{action:?}");
        assert_eq!(volume.act(target + 1, action), Err(Errno::ESTALE));
    }
    assert_eq!(volume.asked(), []);

    // Reading alone is no permission to act, and neither is an old revision.
    let action = ServiceFileCandidate::VolumeAction {
        target_generation: target,
        action: set(LOUDER, 5),
    };
    let mut watcher = Peer::with(&volume.service, 3, reads(&[ServiceId::Volume]));
    watcher.negotiate_up_to(3);
    watcher.drain();
    assert_eq!(watcher.submit(action), Err(Errno::EACCES));
    let mut old = Peer::with(&volume.service, 4, acts());
    old.negotiate_up_to(2);
    old.drain();
    assert_eq!(old.submit(action), Err(Errno::EACCES));
    assert_eq!(volume.provider.submit(action), Err(Errno::EACCES));

    // Another reader's action is in the way of this one, but not its result.
    let mut second = Peer::with(&volume.service, 5, acts());
    second.negotiate_up_to(3);
    second.drain();
    second.submit(action).unwrap();
    assert_eq!(volume.act(target, set(LOUDER, 5)), Err(Errno::EAGAIN));
    let id = volume.asked()[0].0;
    volume.answer(id, ActionOutcome::Refused).unwrap();
    assert_eq!(volume.results(), []);
    volume.act(target, set(LOUDER, 5)).unwrap();
}

#[test]
fn a_target_changes_with_the_devices_and_not_with_a_level() {
    let mut volume = Volume::new();
    let target = volume.target();
    std::thread::sleep(Duration::from_millis(110));
    volume.publish(speakers(700));
    assert_eq!(volume.target(), target);
    let mut other = speakers(700);
    other.output.default_device = Some(4);
    std::thread::sleep(Duration::from_millis(110));
    volume.publish(other);
    assert_ne!(volume.target(), target);
    assert_eq!(volume.act(target, set(LOUDER, 5)), Err(Errno::ESTALE));
}

#[test]
fn a_lock_withdraws_an_action_that_the_provider_has_not_read() {
    let mut volume = Volume::new();
    let target = volume.target();
    volume.act(target, set(LOUDER, 5)).unwrap();
    let submission = volume.reader.submission;
    volume.service.state().set_locked(true, Instant::now());
    assert_eq!(volume.asked(), [], "nothing to perform once locked");
    assert_eq!(volume.results(), [(submission, ActionOutcome::Refused)]);
    assert_eq!(volume.act(target, set(LOUDER, 5)), Err(Errno::ESTALE));

    volume.service.state().set_locked(false, Instant::now());
    std::thread::sleep(Duration::from_millis(110));
    volume.publish(speakers(400));
    assert_eq!(volume.asked(), []);
    assert_eq!(volume.act(target, set(LOUDER, 5)), Err(Errno::ESTALE));

    // One that it has read may still finish, and its result stays readable.
    let target = volume.target();
    volume.act(target, set(LOUDER, 5)).unwrap();
    let (submission, id) = (volume.reader.submission, volume.asked()[0].0);
    volume.service.state().set_locked(true, Instant::now());
    assert_eq!(volume.results(), []);
    volume.answer(id, ActionOutcome::Done).unwrap();
    assert_eq!(volume.results(), [(submission, ActionOutcome::Done)]);
}

#[test]
fn an_action_without_an_answer_ends_as_unknown() {
    // The provider reads it and says nothing.
    let mut volume = Volume::new();
    let target = volume.target();
    volume.act(target, set(LOUDER, 5)).unwrap();
    let (submission, id) = (volume.reader.submission, volume.asked()[0].0);
    assert_eq!(volume.results(), []);
    let later = Instant::now() + Duration::from_secs(2);
    volume.reader.export.advance(later).unwrap();
    assert_eq!(volume.results(), [(submission, ActionOutcome::Unknown)]);
    assert_eq!(volume.answer(id, ActionOutcome::Done), Err(Errno::ESTALE));

    // The provider never reads it, and must not find it later.
    volume.act(target, set(LOUDER, 5)).unwrap();
    assert_eq!(volume.results(), []);
    let later = Instant::now() + Duration::from_secs(2);
    volume.reader.export.advance(later).unwrap();
    assert_eq!(volume.results().len(), 1);
    assert_eq!(volume.asked(), []);

    // The provider ends.
    volume.act(target, set(LOUDER, 5)).unwrap();
    let submission = volume.reader.submission;
    volume.asked();
    volume.provider.export.revoke(Instant::now());
    assert_eq!(volume.results(), [(submission, ActionOutcome::Unknown)]);
    assert_eq!(volume.act(target, set(LOUDER, 5)), Err(Errno::ESTALE));
}

#[test]
fn a_reader_that_leaves_neither_withdraws_its_action_nor_blocks_the_next() {
    let mut volume = Volume::new();
    let target = volume.target();
    let mut second = Peer::with(&volume.service, 3, acts());
    second.negotiate_up_to(3);
    second.drain();
    volume.act(target, set(LOUDER, 5)).unwrap();
    volume.reader.export.revoke(Instant::now());
    let id = volume.asked()[0].0;
    volume.answer(id, ActionOutcome::Done).unwrap();
    volume.reader = second;
    assert_eq!(volume.results(), []);
    volume.act(target, set(LOUDER, 5)).unwrap();
}

#[test]
fn a_waiting_provider_is_woken_once_for_each_action() {
    let mut volume = Volume::new();
    let target = volume.target();
    let now = Instant::now();
    assert_eq!(volume.provider.export.advance(now), Ok(false));
    volume.act(target, set(LOUDER, 5)).unwrap();
    assert_eq!(volume.provider.export.advance(now), Ok(true));
    assert_eq!(volume.provider.export.advance(now), Ok(false));
    assert_eq!(volume.asked().len(), 1);
}

/// Their records exist, but nothing here can lock, log out or shut down yet. A
/// client must not be told otherwise.
#[test]
fn session_and_power_are_not_offered_before_they_can_act() {
    let services = HostServices::new(false);
    for access in [
        reads(&[ServiceId::Session]),
        reads(&[ServiceId::System, ServiceId::Power]),
        ServiceAccess::Provider(ServiceId::Power),
    ] {
        let export =
            ServiceFileExport::new(&access, ServiceFileLimits::default(), services.clone());
        assert_eq!(export.err(), Some(Errno::EINVAL), "{access:?}");
    }
    let mut reader = Peer::with(&services, 1, reads(&[ServiceId::System]));
    assert!(reader.negotiate_up_to(SERVICE_FILE_REVISION).contains(
        &ServiceFileEvent::Negotiated {
            revision: 4,
            profile: ServiceProfile::Reader,
        }
    ));
    reader.drain();
    let refused = [
        ServiceFileCandidate::SessionAction {
            target_generation: 1,
            action: SessionAction::Lock,
        },
        ServiceFileCandidate::PowerAction {
            target_generation: 1,
            action: PowerAction::ShutDown,
        },
    ]
    .map(|action| reader.submit(action));
    assert_eq!(refused, [Err(Errno::EACCES); 2]);
}

#[test]
fn network_needs_revision_4_and_loses_its_facts_after_three_seconds() {
    let services = HostServices::new(false);
    let network = |peer: &mut Peer| {
        let bytes = peer.read(Node::Network)?;
        match decode_service_file_object(&bytes).unwrap() {
            (_, ServiceFileObject::Network { state, .. }) => Ok(state),
            other => panic!("{other:?}"),
        }
    };
    let mut old = Peer::with(&services, 1, reads(&[ServiceId::Network]));
    assert_eq!(published(&old.negotiate_up_to(3)), []);
    assert_eq!(network(&mut old), Err(Errno::EACCES));
    assert_eq!(services.state().network.readers(), 0, "no demand");

    let mut provider = Peer::with(&services, 2, ServiceAccess::Provider(ServiceId::Network));
    let mut reader = Peer::with(&services, 3, reads(&[ServiceId::Network]));
    provider.negotiate_up_to(4);
    assert_eq!(published(&reader.negotiate_up_to(4)), [ServiceId::Network]);
    provider.drain();
    let state = Available(NetworkFacts {
        connection: NetworkConnection::Wired,
        received_bytes_per_second: Some(2048),
        sent_bytes_per_second: None,
    });
    let snapshot = ServiceFileCandidate::NetworkSnapshot {
        demand_generation: 2,
        state,
    };
    provider.submit(snapshot).unwrap();
    assert_eq!(network(&mut reader), Ok(state));
    provider.drain();
    assert_eq!(
        provider.submit(snapshot),
        Err(Errno::EAGAIN),
        "one a second"
    );

    let late = Instant::now() + Duration::from_secs(4);
    services.state().expire(ServiceId::Network, late);
    assert_eq!(network(&mut reader), Ok(Waiting));
}
