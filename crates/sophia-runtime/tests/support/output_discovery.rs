#![cfg(test)]

use super::*;
use crate::{OutputBindingRow, OutputEligibility};
use sophia_protocol::shell_r22::discovery::{MAX_DISCOVERY_BYTES, TargetRole, decode};
use sophia_protocol::{
    ContentOutputFacts, ContentOutputFactsEntry, ContentOutputId, ContentPixelRect,
};

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 9,
    content_grant_epoch: 33,
};

fn two_output_facts() -> ContentOutputFacts {
    ContentOutputFacts {
        grant: GRANT,
        facts_generation: 7,
        outputs: [21, 43]
            .map(|id| ContentOutputFactsEntry {
                output: ContentOutputId { id, generation: 4 },
                local_width: 1920,
                local_height: 1080,
                scale_numerator: 1,
                scale_denominator: 1,
                scale_generation: 2,
            })
            .to_vec(),
    }
}

fn routes() -> (OutputBindings, [OutputBindingKey; 2]) {
    let mut bindings = OutputBindings::new(GRANT).unwrap();
    let facts = two_output_facts();
    bindings
        .publish(&facts, |_| OutputEligibility::Eligible, |_| true)
        .unwrap();
    let keys = std::array::from_fn(|i| {
        let OutputBindingRow::Bound(binding) = bindings.snapshot().unwrap().rows[i] else {
            panic!("expected two bound outputs");
        };
        binding
    });
    (bindings, keys)
}

fn bar(binding: OutputBindingKey, id: u64) -> ContentAllocationSnapshot {
    ContentAllocationSnapshot {
        native_opening: None,
        output: binding.output,
        allocation: ContentAllocationId { id, generation: 1 },
        scale_generation: 2,
        scale_numerator: 1,
        scale_denominator: 1,
        role: 1,
        edge: 1,
        margins: Default::default(),
        logical: Default::default(),
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 36,
        },
        parent: Default::default(),
        anchor_parent_rect: Default::default(),
        allowed_reservation_extent: 36,
    }
}

#[test]
fn sdk_reads_empty_two_bars_popout_on_either_source_and_exact_removal() {
    let (bindings, keys) = routes();
    let mut d = OutputDiscovery::new(GRANT);
    assert_eq!(MAX_DISCOVERY_BYTES, 360);
    assert_eq!(d.bytes().len(), 40);
    let empty = decode(d.bytes(), false).unwrap();
    assert_eq!(
        (empty.grant, empty.channel),
        (GRANT, GRANT.content_grant_epoch)
    );
    assert!(empty.targets.is_empty());
    d.open().unwrap();
    let mut bars = [bar(keys[0], 100), bar(keys[1], 101)];
    bars[1].pixel.height = 48;
    for (key, grant) in keys.into_iter().zip(&bars) {
        d.upsert(&bindings, key, grant).unwrap();
    }
    let pair = d.bytes().to_vec();
    assert_eq!(pair.len(), 168);
    for (i, key) in keys.into_iter().enumerate() {
        let mut child = bar(key, 102 + i as u64);
        child.role = 2;
        child.parent = bars[i].allocation;
        child.pixel.width = 281;
        child.pixel.height = 170;
        d.upsert(&bindings, key, &child).unwrap();
        assert_eq!(d.bytes().len(), 232);
        let record = decode(d.bytes(), false).unwrap();
        assert_eq!(record.targets.len(), 3);
        for grant in [&bars[0], &bars[1], &child] {
            let target = record
                .targets
                .iter()
                .find(|t| t.allocation == grant.allocation)
                .unwrap();
            let route = keys.iter().find(|k| k.output == grant.output).unwrap();
            assert_eq!(target.output, route.output);
            assert_eq!(target.source, u32::from(route.source));
            assert_eq!(target.binding_generation, route.binding_generation);
            assert_eq!(target.width, u64::from(grant.pixel.width));
            assert_eq!(target.height, u64::from(grant.pixel.height));
            assert_eq!(
                target.role,
                if grant.role == 1 {
                    TargetRole::Bar
                } else {
                    TargetRole::Popout
                }
            );
        }
        assert_eq!(d.remove(key, child.parent), Err(EBUSY));
        d.remove(key, child.allocation).unwrap();
        assert_eq!(d.bytes(), pair);
        assert_eq!(d.open(), Err(EBUSY));
    }
    for (key, grant) in keys.into_iter().zip(&bars) {
        d.remove(key, grant.allocation).unwrap();
    }
    assert_eq!(decode(d.bytes(), false).unwrap(), empty);
}

#[test]
fn invalid_updates_keep_the_last_authoritative_record() {
    let (bindings, [a, b]) = routes();
    let mut d = OutputDiscovery::new(GRANT);
    let original = bar(a, 10);
    let mut next = original.clone();
    next.allocation.generation += 1;
    next.pixel.height += 1;
    d.upsert(&bindings, a, &original).unwrap();
    d.upsert(&bindings, a, &next).unwrap();
    let saved = d.bytes().to_vec();
    let record = decode(&saved, false).unwrap();
    assert_eq!(record.targets[0].allocation, next.allocation);
    assert_eq!(record.targets[0].height, 37);
    assert_eq!(d.remove(a, original.allocation), Err(Errno::ESTALE));
    assert_eq!(d.upsert(&bindings, a, &original), Err(Errno::ESTALE));
    assert_eq!(d.upsert(&bindings, b, &next), Err(Errno::ESTALE));
    let stale = OutputBindingKey {
        binding_generation: a.binding_generation + 7,
        ..a
    };
    assert_eq!(d.upsert(&bindings, stale, &next), Err(Errno::ESTALE));
    assert_eq!(d.upsert(&bindings, b, &bar(b, 10)), Err(Errno::EINVAL));
    let mut invalid = bar(a, 11);
    invalid.parent = original.allocation;
    invalid.role = 2;
    assert_eq!(d.upsert(&bindings, a, &invalid), Err(Errno::ESTALE));
    invalid.parent = next.allocation;
    for role in [3, 4] {
        invalid.role = role;
        assert_eq!(d.upsert(&bindings, a, &invalid), Err(Errno::EINVAL));
    }
    assert_eq!(d.bytes(), saved);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn negotiated() -> super::super::ShellFiles {
    use super::super::{JournalBounds, ShellFiles};
    use sophia_protocol::{ContentLimits, shell_r22::selection};
    use std::time::Instant;
    let mut files = ShellFiles::awaiting_negotiation(
        GRANT.connection_epoch,
        "bar",
        false,
        JournalBounds {
            bytes: 65536,
            reserve_bytes: 4096,
        },
        100,
        Instant::now(),
    );
    files.attached = true;
    assert!(!files.disclose_transfer());
    let limits = ContentLimits {
        max_resource_ids: 8,
        max_live_resources: 6,
        max_resource_bytes: 8,
        max_open_transfers: 2,
        max_staging_bytes: 16,
        max_resident_bytes: 48,
        max_retiring_bytes: 48,
        max_control_records: 8,
        ..ContentLimits::prototype(GRANT)
    };
    files
        .complete_negotiation_with_image_revision(
            Some((Vec::new(), limits)),
            selection::BASE | 2,
            selection::REVISION,
        )
        .unwrap();
    assert!(files.disclose_transfer());
    files
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn same_open_file_reads_the_latest_record_and_clunk_withdraws_it() {
    use super::super::{Node, ShellFiles};
    use sophia_9p::{Export, OpenFlags, ReadOutcome};
    let (bindings, [a, _]) = routes();
    let mut files = negotiated();
    assert_eq!(files.transfer_name(), b"pixel-pull-v1");
    let mut handle = files.open(&Node::Trial, OpenFlags(2)).unwrap();
    assert!(matches!(files.open(&Node::Trial, OpenFlags(2)), Err(EBUSY)));
    let mut read = |files: &mut ShellFiles| {
        let ReadOutcome::Ready(bytes) = files.read(&Node::Trial, &mut handle, 0, 360).unwrap()
        else {
            panic!("discovery read should complete immediately");
        };
        assert_eq!(bytes.len() as u64, files.transfer_size());
        decode(&bytes, false).unwrap().targets
    };
    assert!(read(&mut files).is_empty());
    let first = bar(a, 9);
    files
        .discovery
        .as_mut()
        .unwrap()
        .upsert(&bindings, a, &first)
        .unwrap();
    assert_eq!(read(&mut files)[0].allocation, first.allocation);
    files
        .discovery
        .as_mut()
        .unwrap()
        .remove(a, first.allocation)
        .unwrap();
    assert!(read(&mut files).is_empty());
    assert_eq!(
        files.write(&Node::Trial, &mut handle, 0, b"SP1O"),
        Err(Errno::EAGAIN)
    );
    files.release(Node::Trial, Some(handle));
    assert!(!files.disclose_transfer());
    assert_eq!(files.transfer_size(), 0);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "output_discovery_pull.rs"]
mod pull;
