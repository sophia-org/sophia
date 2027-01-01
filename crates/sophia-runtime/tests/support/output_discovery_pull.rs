//! Exercise the actual copy helpers, SDK wire records and content owner.
use super::super::super::{Node, ShellFiles};
use super::*;
use crate::ContentResourceStore;
use crate::image_budget::ImageBudget;
use crate::private_transfer::{
    Grant, OutputPullPanels, PanelBudget, Pull, Receiver, Scope, Step, Target,
};
use sophia_9p::{Export, OpenFlags, ReadOutcome};
use sophia_protocol::{
    ContentResourceId, ShellContentRecord, SurfaceId,
    shell_files::decode_shell_file_resource_status, shell_r22::loans,
};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

fn offer(key: OutputBindingKey, number: u64, id: u64, generation: u64) -> loans::Offer {
    loans::Offer {
        grant: GRANT,
        number,
        channel: GRANT.content_grant_epoch,
        binding_generation: key.binding_generation,
        output: key.output,
        allocation: ContentAllocationId {
            id: key.output.id,
            generation: 1,
        },
        resource: ContentResourceId { id, generation },
        width: 2,
        height: 1,
        damage: loans::Area {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
        },
    }
}

fn finish(f: &mut ShellFiles, store: &mut ContentResourceStore, i: usize) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        assert!(Instant::now() < deadline);
        match f.visit_output(i, store, Instant::now(), 0, false).unwrap() {
            Some(Step::Waiting) => std::thread::yield_now(),
            Some(Step::Complete) => break,
            other => panic!("unexpected helper progress {other:?}"),
        }
    }
    f.finish_output(i, store).unwrap();
    assert!(f.output_interest(i).is_none());
}

fn journal(f: &ShellFiles, offset: u64, count: u32) -> Vec<u8> {
    let ReadOutcome::Ready(bytes) = f.journal().read(offset, count).unwrap() else {
        panic!("committed record missing");
    };
    assert_eq!(bytes.len(), count as usize);
    bytes
}

fn terminal(f: &ShellFiles, offset: u64, seq: u64, offer: loans::Offer, cancelled: bool) {
    let status = decode_shell_file_resource_status(&journal(f, offset, 88)).unwrap();
    let ShellContentRecord::ResourceStatus(s) = status.record else {
        panic!("missing status")
    };
    assert_eq!(status.transaction.raw(), offer.number);
    assert_eq!(s.resource, offer.resource);
    assert_eq!(
        (s.status, s.reason, s.admitted_bytes),
        if cancelled { (4, 11, 0) } else { (2, 0, 8) }
    );
    let release = loans::Release::decode(&journal(f, offset + 88, 96), seq + 1).unwrap();
    assert_eq!(release.number, offer.number);
    assert_eq!(release.resource, offer.resource);
    assert_eq!(release.cancelled, cancelled);
}

#[test]
#[ignore = "requires the isolated Linux intake guest with 32 MiB of pinned destinations"]
fn two_output_pull_wire_cancels_waiting_and_discards_confirmed_copy_on_withdrawal() {
    copy_on_withdrawal(false);
}

// Hold the result of an issued request in the existing test probe. The
// helper runs normally, but the owner has no confirmation at the deadline.
#[cfg(feature = "test-support")]
#[test]
fn an_unconfirmed_copy_on_unplug_faults_without_releasing_the_source() {
    copy_on_withdrawal(true);
}

fn copy_on_withdrawal(wait_for_deadline: bool) {
    let _slot = crate::resident_slot::resident_test_slot();
    let mut files = negotiated();
    let mut store =
        ContentResourceStore::new_two_bars_with_popout(files.content_limits.clone().unwrap())
            .unwrap();
    let (bindings, [a, b]) = routes();
    assert_eq!((a.source, b.source), (1, 2));
    for k in [a, b] {
        let mut target = bar(k, k.output.id);
        target.pixel.width = 2;
        target.pixel.height = 1;
        files
            .discovery
            .as_mut()
            .unwrap()
            .upsert(&bindings, k, &target)
            .unwrap();
    }
    files.bindings = Some(bindings);
    let mut handle = files.open(&Node::Trial, OpenFlags(2)).unwrap();
    let capacity = 4 << 20;
    let queue_bytes = Receiver::<Pull>::source_charge(capacity).unwrap();
    let grant = Grant {
        scope: Scope {
            connection: GRANT.connection_epoch,
            grant: GRANT.content_grant_epoch,
            channel: GRANT.content_grant_epoch,
            target: Target::Component(SurfaceId::new(0, 1)),
        },
        max_width: 3840,
        max_height: 2160,
        capacity,
        queue_bytes,
    };
    let budget = PanelBudget {
        bytes: ImageBudget::new(10 * queue_bytes),
        sources: ImageBudget::new(2),
    };
    let (mut prepared, _exits) = OutputPullPanels::prepare(grant, &budget).unwrap();
    let (_relay, mut channel) = crate::LaunchChannel::reserve(2).unwrap();
    prepared.attach(&mut channel).unwrap();
    let [left, right] = channel.panel_sources.take().unwrap().map(File::from);
    let work = [
        sophia_wake::Wake::new().unwrap(),
        sophia_wake::Wake::new().unwrap(),
    ];
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    #[cfg(feature = "test-support")]
    let measured = prepared.measured;
    files
        .install_output_pull(
            GRANT,
            tx,
            prepared.into_test_panels(),
            work.each_ref().map(|w| w.notifier()),
            #[cfg(feature = "test-support")]
            measured,
        )
        .unwrap();
    #[cfg(feature = "test-support")]
    {
        assert!(files.output_pull_probe().unwrap().first_discovery.is_none());
        let ReadOutcome::Ready(record) = files.read(&Node::Trial, &mut handle, 0, 360).unwrap()
        else {
            panic!()
        };
        let probe = files.output_pull_probe().unwrap();
        assert_eq!(probe.source_bytes, [4 << 20; 2]);
        assert_eq!(probe.destination_bytes, [16 << 20; 2]);
        assert_eq!(probe.first_discovery_count, Some(360));
        assert_eq!(probe.first_discovery, Some(record));
        assert_eq!(probe.grant, GRANT);
        assert_eq!(probe.settled, [0, 0]);
        assert!(files.cancel_next_waiting_output(0).is_err());
        files.cancel_next_waiting_output(2).unwrap();
        assert!(files.cancel_next_waiting_output(1).is_err());
    }
    let first = offer(a, 1, 1, 1);
    let second = offer(b, 2, 2, 1);
    let retry = offer(b, 3, 2, 2);
    let write = |f: &mut ShellFiles, handle: &mut _, o: loans::Offer| {
        f.write(&Node::Trial, handle, 0, &o.encode().unwrap())
    };
    // A path outside the registry input visit cannot spend the loan.
    assert_eq!(write(&mut files, &mut handle, first), Err(Errno::ESTALE));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    let future = loans::Offer {
        binding_generation: 19,
        ..first
    };
    assert_eq!(write(&mut files, &mut handle, future), Err(Errno::EINVAL));
    let wrong = loans::Offer {
        output: b.output,
        ..first
    };
    assert_eq!(write(&mut files, &mut handle, wrong), Err(Errno::ESTALE));
    assert_eq!(write(&mut files, &mut handle, first), Ok(128));
    assert_eq!(write(&mut files, &mut handle, first), Err(Errno::EAGAIN));
    assert_eq!(write(&mut files, &mut handle, second), Ok(128));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    for wake in &work {
        assert!(
            wake.wait(Some(Instant::now() + Duration::from_secs(1)))
                .unwrap()
        );
        wake.clear().unwrap();
    }
    assert_eq!(files.journal().records(), 0);
    // The ordinary build takes real pressure. The guest probe cancels
    // only the next eligible offer on source two, with no pressure set.
    let restricted = !cfg!(feature = "test-support");
    assert_eq!(
        files.visit_output(1, &mut store, Instant::now(), 0, restricted),
        Ok(None)
    );
    terminal(&files, 0, 1, second, true);
    #[cfg(feature = "test-support")]
    {
        let probe = files.output_pull_probe().unwrap();
        assert_eq!(probe.cancelled, [0, 1]);
        assert_eq!(probe.issued, [None, None]);
        assert_eq!(probe.settled, [0, 1]);
        assert!(files.cancel_next_waiting_output(1).is_err());
    }
    assert!(store.output_drained(files.output_owner().unwrap(), b));
    assert!(!store.output_drained(files.output_owner().unwrap(), a));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    assert_eq!(write(&mut files, &mut handle, retry), Ok(128));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    left.write_all_at(&[11, 1, 2, 255, 11, 1, 2, 255], 0)
        .unwrap();
    right
        .write_all_at(&[22, 1, 2, 255, 22, 1, 2, 255], 0)
        .unwrap();
    for (i, o) in [first, retry].into_iter().enumerate() {
        assert_eq!(
            files.visit_output(i, &mut store, Instant::now(), 0, false),
            Ok(Some(Step::Progress))
        );
        let request =
            loans::Request::decode(&journal(&files, 184 + i as u64 * 96, 96), 3 + i as u64)
                .unwrap();
        assert_eq!(request.number, o.number);
        assert_eq!(request.resource, o.resource);
    }
    assert_ne!(
        files.output_interest(0).unwrap().as_raw_fd(),
        files.output_interest(1).unwrap().as_raw_fd()
    );
    #[cfg(feature = "test-support")]
    {
        let deadline = files.transfer_deadline();
        assert!(files.hold_output_pull(0, true).is_err());
        files.hold_output_pull(1, true).unwrap();
        assert!(files.hold_output_pull(2, true).is_err());
        assert_eq!(
            files.output_pull_probe().unwrap().issued,
            [Some(1), Some(3)]
        );
        assert!(files.output_interest(0).is_none());
        assert!(files.output_interest(1).is_some());
        assert_eq!(
            files.visit_output(0, &mut store, Instant::now(), 0, false),
            Ok(Some(Step::Waiting))
        );
        assert_eq!(files.transfer_deadline(), deadline);
    }
    files
        .discovery
        .as_mut()
        .unwrap()
        .remove(a, first.allocation)
        .unwrap();
    finish(&mut files, &mut store, 1);
    terminal(&files, 376, 5, retry, false);
    if wait_for_deadline {
        let bindings = files.bindings.as_mut().unwrap();
        let mut unplugged = two_output_facts();
        unplugged.facts_generation += 1;
        unplugged.outputs.remove(0);
        let mut returned = two_output_facts();
        returned.facts_generation += 2;
        for facts in [unplugged, returned] {
            bindings
                .publish(&facts, |_| OutputEligibility::Eligible, |_| true)
                .unwrap();
            let rows = &bindings.snapshot().unwrap().rows;
            assert!(rows.contains(&OutputBindingRow::Retiring(a)));
            assert!(rows.contains(&OutputBindingRow::Bound(b)));
            assert_eq!(rows.len(), 2);
        }

        let deadline = files.transfer_deadline().unwrap();
        assert_eq!(
            files.visit_output(0, &mut store, deadline - Duration::from_nanos(1), 0, false),
            Ok(Some(Step::Waiting))
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(files.journal().records(), 6);
        assert_eq!(
            files.visit_output(0, &mut store, deadline, 0, false),
            Err(Errno::EIO)
        );
        let fault = rx.try_recv().unwrap();
        assert_eq!(fault.number, first.number);
        assert_eq!(fault.scope.connection, GRANT.connection_epoch);
        assert_eq!(fault.cause, crate::private_transfer::Failure::Deadline);
        // Closing the file abandons the transfer. Neither the deadline nor
        // closing it can stand in for a confirmation from the helper.
        assert_eq!(files.journal().records(), 6);
        files.release(Node::Trial, Some(handle));
        assert!(files.output_transfer.is_none());
        assert_eq!(files.journal().records(), 6);
        assert!(!store.output_drained(files.output_owner().unwrap(), a));
        assert_eq!(
            files
                .bindings
                .as_mut()
                .unwrap()
                .settle_retirement(a, |_| true),
            Err(crate::OutputBindingError::LoanHeld)
        );
        return;
    }
    #[cfg(feature = "test-support")]
    {
        let probe = files.output_pull_probe().unwrap();
        assert_eq!(probe.issued, [Some(1), None]);
        assert_eq!(probe.settled, [0, 2]);
        assert_eq!(probe.cancelled, [0, 1]);
        assert_eq!(probe.held, [true, false]);
        work[0].clear().unwrap();
        files.hold_output_pull(1, false).unwrap();
        assert!(
            work[0]
                .wait(Some(Instant::now() + Duration::from_secs(1)))
                .unwrap()
        );
        assert!(files.output_interest(0).is_some());
    }
    let held = store.lease(GRANT, retry.resource).unwrap();
    assert_eq!(held.cpu_bytes().unwrap(), [22, 1, 2, 255, 22, 1, 2, 255]);
    finish(&mut files, &mut store, 0);
    #[cfg(feature = "test-support")]
    assert_eq!(files.output_pull_probe().unwrap().settled, [1, 2]);
    terminal(&files, 560, 7, first, true);
    assert!(store.output_drained(files.output_owner().unwrap(), a));
    assert_eq!(files.journal().records(), 8);
    assert!(files.transfer_deadline().is_none());
    assert!(rx.try_recv().is_err());
    work[1].clear().unwrap();
    store.retire_output(b).unwrap();
    assert!(store.take_event().is_none());
    drop(held);
    assert!(
        work[1]
            .wait(Some(Instant::now() + Duration::from_secs(1)))
            .unwrap()
    );
    store.collect();
    assert!(
        matches!(store.take_event().unwrap().record, ShellContentRecord::ResourceReleased(r) if r.resource == retry.resource)
    );
    assert!(!store.output_drained(files.output_owner().unwrap(), b));
    store.confirm_isb_release(retry.resource).unwrap();
    assert!(store.output_drained(files.output_owner().unwrap(), b));

    // An SP1O crossing the last forced dismissal spends its numbers, but
    // never gets SP1Q. The child is absent from discovery throughout.
    let mut child = bar(b, 71);
    child.role = 2;
    child.parent = second.allocation;
    child.pixel.width = 2;
    child.pixel.height = 1;
    let discovery = files.discovery.as_mut().unwrap();
    let bars = discovery.bytes().to_vec();
    let bindings = files.bindings.as_ref().unwrap();
    discovery.upsert(bindings, b, &child).unwrap();
    discovery.dismiss(b, child.allocation).unwrap();
    assert_eq!(discovery.bytes(), bars);
    let crossing = loans::Offer {
        allocation: child.allocation,
        ..offer(b, 4, 3, 1)
    };
    let other = loans::Offer {
        allocation: child.allocation,
        ..offer(a, 4, 3, 1)
    };
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    assert_eq!(write(&mut files, &mut handle, other), Err(Errno::ESTALE));
    assert_eq!(write(&mut files, &mut handle, crossing), Ok(128));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    assert_eq!(
        files.visit_output(1, &mut store, Instant::now(), 0, false),
        Ok(None)
    );
    terminal(&files, 744, 9, crossing, true);
    assert!(store.popout_drained(files.output_owner().unwrap()));

    child.allocation.id += 1;
    let discovery = files.discovery.as_mut().unwrap();
    discovery
        .upsert(files.bindings.as_ref().unwrap(), b, &child)
        .unwrap();
    let older = loans::Offer {
        allocation: crossing.allocation,
        ..offer(b, 5, 3, 2)
    };
    let newer = loans::Offer {
        allocation: child.allocation,
        ..older
    };
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    assert_eq!(write(&mut files, &mut handle, older), Err(Errno::ESTALE));
    files
        .discovery
        .as_mut()
        .unwrap()
        .remove(b, child.allocation)
        .unwrap();
    assert_eq!(write(&mut files, &mut handle, newer), Err(Errno::ESTALE));
    std::mem::swap(&mut store, files.output_visit_store.as_deref_mut().unwrap());
    files.release(Node::Trial, Some(handle));
    assert!(files.output_transfer.is_none());
}
