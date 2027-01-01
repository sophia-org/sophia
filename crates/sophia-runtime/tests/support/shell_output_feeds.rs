//! The negotiated two-source export, no KMS or copy helper.
use super::*;
use crate::{OutputBindingRow, OutputEligibility};
use sophia_protocol::{ContentOutputFactsEntry, ContentOutputId};
use wire::selection::{BASE, REVISION, TARGET_POINTER};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 41,
    content_grant_epoch: 43,
};

fn files() -> ShellFiles {
    let bounds = crate::shell_transport::files::journal_bounds(wire::allocation::RESULT_BYTES);
    assert_eq!((bounds.bytes, bounds.reserve_bytes), (65536, 13312));
    ShellFiles::awaiting_negotiation(41, "bar", false, bounds, 100, Instant::now())
}

fn selected(extensions: u64) -> (ShellFiles, ContentAllocationStore) {
    let mut files = files();
    let mut limits = ContentLimits::prototype(GRANT);
    limits.max_resource_bytes = 2 << 20;
    limits.max_staging_bytes = 4 << 20;
    limits.max_resident_bytes = 12 << 20;
    limits.max_retiring_bytes = 12 << 20;
    limits.max_allocations_total = 3;
    limits.max_allocations_per_output = 2;
    limits.max_popouts_per_output = 1;
    limits.max_live_resources = 6;
    limits.max_open_transfers = 2;
    limits.max_candidate_targets = 128;
    limits.max_popout_extent_px = 2048;
    let store = ContentAllocationStore::new(limits.clone()).unwrap();
    let header = ShellFileHeader {
        kind: ShellFileKind::Limits,
        connection_epoch: 41,
        submission_id: 0,
        sequence: 0,
    };
    let encoded = wire::selection::Limits {
        base: crate::panel_r20::r20_limits(&limits, Default::default()),
        max_bar_sources: 2,
    }
    .encode(header, extensions)
    .unwrap();
    assert_eq!(encoded.len(), 360);
    files.attached = true;
    files
        .complete_negotiation_with_image_revision(
            Some((encoded, limits)),
            BASE | 2 | extensions,
            REVISION,
        )
        .unwrap();
    (files, store)
}

fn publish(
    files: &mut ShellFiles,
    store: &mut ContentAllocationStore,
    generation: u64,
    n: u64,
) -> Result<(), crate::ShellTransportError> {
    let facts = ContentOutputFacts {
        grant: GRANT,
        facts_generation: generation,
        outputs: (1..=n)
            .map(|id| ContentOutputFactsEntry {
                output: ContentOutputId { id, generation: 1 },
                local_width: 800,
                local_height: 600,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 1,
            })
            .collect(),
    };
    files.update_bindings(
        store,
        TransactionId::from_raw(generation),
        &facts,
        |owner, commit| owner.publish(&facts, |_| OutputEligibility::Eligible, commit),
    )
}

fn read(files: &mut ShellFiles, node: Node, handle: &mut Handle) -> Vec<u8> {
    let ReadOutcome::Ready(bytes) = files.read(&node, handle, 0, 1024).unwrap() else {
        panic!("whole file expected")
    };
    bytes
}

#[test]
fn bindings_are_disclosed_only_for_the_two_exact_selections() {
    let visible = |files: &ShellFiles| {
        files
            .root_entries()
            .iter()
            .any(|(name, _)| *name == b"output-bindings")
    };
    let mut old = files();
    assert!(!visible(&old));
    old.complete_negotiation(None, 3).unwrap();
    assert!(!visible(&old));
    for extensions in [0, TARGET_POINTER] {
        let (mut f, mut store) = selected(extensions);
        assert!(visible(&f));
        assert!(matches!(
            f.open(&Node::OutputBindings, OpenFlags(0)),
            Err(Errno::EAGAIN)
        ));
        assert!(f.open(&Node::OutputBindings, OpenFlags(1)).is_err());
        let mut pull = f.open(&Node::Trial, OpenFlags(2)).unwrap();
        let ReadOutcome::Ready(sp2d) = f.read(&Node::Trial, &mut pull, 0, 360).unwrap() else {
            panic!()
        };
        assert_eq!(sp2d.len(), 40);
        let discovery = wire::discovery::decode(&sp2d, false).unwrap();
        assert_eq!(discovery.channel, 43);
        assert!(discovery.targets.is_empty());
        publish(&mut f, &mut store, 1, 2).unwrap();
        let ReadOutcome::Ready(events) = f.journal.read(0, 1024).unwrap() else {
            panic!()
        };
        assert_eq!(events.len(), 112);
        let mut rows = events.as_chunks::<56>().0.iter().map(|record| {
            decode_shell_file_object_published_at_revision(record, REVISION).unwrap()
        });
        assert_eq!(rows.next().unwrap().object, ShellFileKind::Outputs);
        let second = rows.next().unwrap();
        assert_eq!(second.object, ShellFileKind::OutputBindings);
        assert_eq!(second.generation, 1);
        assert_eq!(second.qid, f.describe(&Node::OutputBindings, None).qid_path);
        assert!(decode_shell_file_object_published_at_revision(&events[56..], 20).is_err());
        assert!(
            f.publish_object(ShellFileKind::Outputs, &[], false)
                .is_err()
        );
        assert!(store.pending_event().is_none());
    }
}

#[test]
fn old_pin_survives_the_pair_and_a_binding_only_replacement() {
    let (mut f, mut store) = selected(0);
    publish(&mut f, &mut store, 1, 2).unwrap();
    let node = Node::OutputBindings;
    let mut pin = f.open(&node, OpenFlags(0)).unwrap();
    let old = read(&mut f, node, &mut pin);
    let old_qid = f.describe(&node, Some(&pin)).qid_path;
    publish(&mut f, &mut store, 2, 1).unwrap();
    let outputs = f.describe(&Node::Outputs, None).qid_path;
    let next = f.next_qid();
    let snapshot = f.bindings.as_ref().unwrap().snapshot().unwrap();
    let key = snapshot
        .rows
        .iter()
        .find_map(|row| match row {
            OutputBindingRow::Retiring(key) => Some(*key),
            _ => None,
        })
        .unwrap();
    let facts = ContentOutputFacts {
        grant: GRANT,
        facts_generation: 2,
        outputs: store.outputs().to_vec(),
    };
    f.update_bindings(
        &mut store,
        TransactionId::from_raw(3),
        &facts,
        |owner, commit| owner.settle_retirement(key, commit),
    )
    .unwrap();
    assert_eq!(f.describe(&Node::Outputs, None).qid_path, outputs);
    assert_eq!(f.next_qid(), next + 1);
    assert_eq!(f.journal.records(), 5);
    assert_eq!(f.describe(&node, Some(&pin)).qid_path, old_qid);
    assert_eq!(read(&mut f, node, &mut pin), old);
    assert!(matches!(f.open(&node, OpenFlags(0)), Err(EBUSY)));
    f.release(node, Some(pin));
    let mut current = f.open(&node, OpenFlags(0)).unwrap();
    let new = wire::OutputBindings::decode(&read(&mut f, node, &mut current), 2).unwrap();
    assert_eq!(
        (new.facts_generation, new.bindings_revision, new.rows.len()),
        (2, 3, 1)
    );
    let qid = f.next_qid();
    publish(&mut f, &mut store, 2, 1).unwrap();
    assert_eq!(f.next_qid(), qid);
}

#[test]
fn one_free_ordinary_record_spends_neither_qid_and_retry_is_atomic() {
    let (mut f, mut store) = selected(0);
    let body = encode_shell_file_submitted_body_at_revision(
        ShellFileSubmitted {
            submission_id: 1,
            candidate_kind: ShellFileKind::Negotiate,
        },
        8,
    )
    .unwrap();
    for _ in 0..191 {
        f.journal
            .append(ShellFileKind::Submitted, &body, false)
            .unwrap();
    }
    let next = f.next_qid();
    assert_eq!(
        publish(&mut f, &mut store, 1, 2),
        Err(crate::ShellTransportError::ContentQueueSaturated)
    );
    assert_eq!(
        (f.next_qid(), f.journal.records(), store.facts_generation()),
        (next, 191, 0)
    );
    assert!(f.outputs.current.is_none() && f.output_bindings.current.is_none());
    assert_eq!(f.bindings.as_ref().unwrap().last_issued(), 0);
    f.journal
        .ack(
            ShellFileAck {
                connection_epoch: 41,
                sequence: 1,
            },
            Instant::now(),
        )
        .unwrap();
    publish(&mut f, &mut store, 1, 2).unwrap();
    assert_eq!(
        (f.next_qid(), f.journal.records(), store.facts_generation()),
        (next + 2, 192, 1)
    );
}

#[test]
fn qid_exhaustion_never_leaves_a_half_pair() {
    let (mut f, mut store) = selected(0);
    f.next_qid = u64::MAX - 1;
    assert!(publish(&mut f, &mut store, 1, 2).is_err());
    assert_eq!(f.next_qid(), u64::MAX - 1);
    assert_eq!(store.facts_generation(), 0);
    assert_eq!(f.journal.records(), 0);
    assert!(f.bindings.as_ref().unwrap().snapshot().is_none());
}

#[path = "shell_output_socket.rs"]
mod socket;
