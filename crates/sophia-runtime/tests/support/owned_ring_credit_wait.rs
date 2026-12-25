//! The two journal holds of an owned-ring offer while queued `Outputs` block
//! the way (t405). These tests record behaviour. They do not decide whether
//! the code or the contract should change.
//!
//! An offer holds journal room for its status and for its slot release. The
//! status still has to pass through the output queue, and the release has to
//! follow the status, so held room does not mean immediate publication.
//!
//! Both cases queue the same `Outputs` record and differ only in whether the
//! facts generation changed, which decides what happens to the offer.
use super::*;
use crate::shell_transport::outbox::tests::files::Peer;

/// What the peer was told about its offer.
#[derive(Debug, PartialEq, Eq)]
struct Settled {
    status: u16,
    reason: u16,
    release_reason: u16,
}

/// Runs a peer operation while the owner only serves its requests. Queued
/// records and ring work move only when the test asks for it.
fn drive<R: Send>(
    transport: &mut ShellComponentTransport,
    operation: impl FnOnce() -> R + Send,
) -> R {
    std::thread::scope(|scope| {
        let peer = scope.spawn(operation);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !peer.is_finished() {
            transport.files_mut().unwrap().turn().unwrap();
            assert!(Instant::now() < deadline, "ring peer hung");
            std::thread::yield_now();
        }
        peer.join().unwrap()
    })
}

/// Journal records published and unacknowledged, places held, records queued.
fn places(transport: &ShellComponentTransport) -> (usize, usize, usize) {
    let facts = transport.transport_facts();
    let journal = facts.journal.unwrap();
    (journal.records, journal.held, facts.outbox.len())
}

fn settle_behind_outputs(facts_generation: u64) -> Settled {
    let directory = std::env::temp_dir().join(format!(
        "shell-owned-ring-credit-{}-{facts_generation}",
        std::process::id()
    ));
    let (mut transport, mut epochs) = listen(&directory);
    let path = transport.socket_path().to_owned();
    let image_path = directory.join("image.sock");
    let mut owner = OwnedCopyOwner::default();
    let mut worker = IsbValidationWorker::new(4, 4 << 20).unwrap();
    let (mut wire, _socket, _ring) = std::thread::scope(|scope| {
        let peer = scope.spawn(|| connect_ring(&path, &image_path));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut negotiated = false;
        while !peer.is_finished() {
            assert!(Instant::now() < deadline, "ring setup stalled");
            if negotiated {
                transport.service_owner_turn(&mut epochs).unwrap();
                owner
                    .service(
                        &mut transport,
                        &mut epochs,
                        &mut worker,
                        0,
                        Instant::now(),
                        0,
                    )
                    .unwrap();
            } else {
                negotiated = transport
                    .poll_negotiation(&mut epochs, 65536)
                    .unwrap()
                    .is_some();
            }
            std::thread::yield_now();
        }
        peer.join().unwrap()
    });
    // `ChannelClosed` keeps one place for as long as the channel is open.
    assert_eq!(places(&transport), (0, 1, 0));
    supply_allocation(&mut epochs);

    // One fixed time from here on, so no real deadline can pass in the test.
    let now = Instant::now();
    let mut service = |transport: &mut ShellComponentTransport,
                       epochs: &mut ContentEpochRegistry,
                       completion: Option<IsbValidationCompletion>| {
        if let Some(completion) = completion {
            assert!(owner.receive(completion).is_ok());
        }
        owner
            .service(transport, epochs, &mut worker, 0, now, 0)
            .unwrap();
        let completion = (owner.pending() == 1 && owner.releasing().is_empty()).then(|| {
            // The copy itself finishes here; its result is delivered later.
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(completion) = worker.take_completed().unwrap() {
                    break completion;
                }
                assert!(Instant::now() < deadline, "bounded worker completion");
                std::thread::yield_now();
            }
        });
        (completion, owner.pending(), owner.releasing().len())
    };

    // Admission of the offer holds two more places.
    let offered = offer(1, 2, RESOURCE_ONE);
    let written = drive(&mut transport, || wire.peer.write(7, &offered.encode()).0);
    assert_eq!(written, 119);
    let (completion, pending, releasing) = service(&mut transport, &mut epochs, None);
    assert!(completion.is_some());
    assert_eq!((pending, releasing), (1, 0));
    assert_eq!(places(&transport), (0, 3, 0));

    // Fill the ordinary part with Actions and their cancellations.
    let general = usize::from(SHELL_FILE_MAX_JOURNAL_RECORDS - SHELL_FILE_TERMINAL_RESERVE_RECORDS);
    for event_id in 1..=general as u64 / 2 {
        for kind in [1, 3] {
            let action = ContentAction {
                grant: GRANT,
                output: OUTPUT,
                candidate_generation: 1,
                presentation_epoch: 1,
                interaction_generation: 1,
                allocation: ALLOCATION,
                target_id: 1,
                target_generation: 1,
                action_id: 1,
                event_id,
                kind,
                reason: 0,
            };
            transport
                .send_content_action(&mut epochs, TransactionId::from_raw(event_id), &action)
                .unwrap();
            assert!(Peer::drain(&mut transport));
        }
    }
    assert_eq!(places(&transport), (general, 3, 0));

    // Queue `Outputs`. Only a new generation goes through the allocation
    // store. The other case repeats the current facts, which Session would not.
    let facts = TransactionId::from_raw(700);
    if facts_generation == 1 {
        transport
            .send_content_record(
                &mut epochs,
                facts,
                &ShellContentRecord::OutputFacts(ContentOutputFacts {
                    grant: GRANT,
                    facts_generation,
                    outputs: vec![output_row()],
                }),
            )
            .unwrap();
    } else {
        transport
            .publish_content_output_facts(&mut epochs, facts, facts_generation, vec![output_row()])
            .unwrap();
    }
    assert!(!Peer::drain(&mut transport));
    assert_eq!(places(&transport), (general, 3, 1));

    // The copy settles. Its release cannot go before its status, and its
    // status may not overtake the queue, so both holds stay unspent.
    let (_, pending, releasing) = service(&mut transport, &mut epochs, completion);
    assert_eq!((pending, releasing), (1, 1));
    assert_eq!(places(&transport), (general, 3, 1));

    // The status joins the queue. The journal has room for it, but not a turn.
    transport
        .flush_content_resource_events(&mut epochs)
        .unwrap();
    let files = transport.files_mut().unwrap();
    assert!(
        files
            .export()
            .journal()
            .fits(SHELL_FILE_HEADER_BYTES + 56, true)
    );
    assert!(!Peer::drain(&mut transport));
    assert_eq!(places(&transport), (general, 3, 2));
    let (_, pending, releasing) = service(&mut transport, &mut epochs, None);
    assert_eq!((pending, releasing), (1, 1));
    assert_eq!(places(&transport), (general, 3, 2));
    assert!(transport.transport_facts().owned_live_credits[0].status_reserved);

    // One acknowledgement lets `Outputs` and then the status be published.
    // The status spends its own hold.
    drive(&mut transport, || {
        let first = wire.peer.next_event();
        ack(&mut wire.peer, &first);
    });
    assert_eq!(places(&transport), (general - 1, 3, 2));
    assert!(Peer::drain(&mut transport));
    assert_eq!(places(&transport), (general + 1, 2, 0));
    assert!(!transport.transport_facts().owned_live_credits[0].status_reserved);

    // Only now can the ring owner publish the release, which ends the offer.
    let (_, pending, releasing) = service(&mut transport, &mut epochs, None);
    assert_eq!((pending, releasing), (0, 0));
    assert_eq!(places(&transport), (general + 2, 1, 0));
    assert!(transport.transport_facts().owned_live_credits.is_empty());

    // The peer sees the same order, with nothing in between.
    let events = drive(&mut transport, || {
        (0..general + 2)
            .map(|_| wire.peer.next_event())
            .collect::<Vec<_>>()
    });
    let [outputs, status, release] = &events[general - 1..] else {
        panic!("three records follow the Actions");
    };
    let outputs = decode_shell_file_record_at_revision(outputs, ShellFileClass::Event, 10).unwrap();
    assert_eq!(outputs.header.kind, ShellFileKind::ObjectPublished);
    let sequence = outputs.header.sequence;
    let header = decode_shell_file_record_at_revision(status, ShellFileClass::Event, 10)
        .unwrap()
        .header;
    assert_eq!(header.sequence, sequence + 1);
    let status = decode_shell_file_resource_status_at_revision(status, 10).unwrap();
    assert_eq!(status.transaction.raw(), offered.request.slot.offer);
    let ShellContentRecord::ResourceStatus(status) = status.record else {
        panic!("expected ResourceStatus record");
    };
    assert_eq!(status.resource, RESOURCE_ONE);
    let release = Event::decode(release).unwrap();
    assert_eq!(release.sequence, sequence + 2);
    assert_eq!(release.kind, EventKind::SlotReleased);
    assert_eq!(release.slot, offered.request.slot);
    assert_eq!(release.resource, RESOURCE_ONE);
    assert!(!release.changed_generation);

    transport.disconnect(&mut epochs).unwrap();
    drop(transport);
    assert!(!directory.exists());
    Settled {
        status: status.status,
        reason: status.reason,
        release_reason: release.reason,
    }
}

/// The blocked queue delays an accepted image. It does not change its result.
#[test]
fn an_accepted_copy_waits_with_both_holds_behind_unchanged_outputs() {
    assert_eq!(
        settle_behind_outputs(1),
        Settled {
            status: 2,
            reason: ContentReason::None as u16,
            release_reason: ContentReason::None as u16,
        }
    );
}

/// New output facts make the offer's topology old before its copy settles, so
/// the same wait ends in a rejection. The output and allocation still exist.
#[test]
fn a_copy_offered_for_older_outputs_waits_with_both_holds_and_is_rejected() {
    assert_eq!(
        settle_behind_outputs(2),
        Settled {
            status: 3,
            reason: ContentReason::AllocationLost as u16,
            release_reason: ContentReason::AllocationLost as u16,
        }
    );
}
