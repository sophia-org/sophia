use super::*;
use crate::{
    EngineInstance, WindowImageDamage, WindowImageLayout, WindowImages, image_budget::ImageBudget,
};
use sophia_protocol::{Rect, Size, SurfaceId};

fn layout() -> WindowImageLayout {
    WindowImageLayout {
        frame: 1,
        size: Size {
            width: 1,
            height: 1,
        },
        stride: 4,
        format: 1,
    }
}

#[test]
fn one_ticket_per_live_or_queued_image_and_no_place_past_the_bound() {
    let (worker, rx) = Worker::channel(PLACES + 1);
    let mut held: Vec<_> = (0..PLACES).map(|_| worker.reserve().unwrap()).collect();
    assert!(worker.reserve().is_none());
    drop(held.pop());
    assert!(worker.reserve().is_some());
    assert!(rx.try_recv().is_err());
}

#[test]
fn held_release_keeps_the_place_and_charge_off_the_display_thread() {
    let _resident_slot = crate::resident_slot::resident_test_slot();
    // The queue has no consumer yet. The renderer must be able to
    // leave before the first unmap and the owner cannot spend the debit.
    let (worker, rx) = Worker::channel(PLACES + 1);
    let images = WindowImages::new(SurfaceId::new(1, 1), || {});
    let n = sophia_linux_peer::ResidentPixels::extent(4).unwrap();
    let budget = ImageBudget::new(n as u64);
    let charge = budget.reserve(n as u64).unwrap();
    let mut bytes = images
        .reserve_resident(4, n, worker.reserve().unwrap(), Box::new(charge))
        .unwrap();
    bytes.bytes_mut().copy_from_slice(&[1, 2, 3, 255]);
    let first = bytes.accept(layout()).ok().unwrap();
    let bytes = first.reclaim().ok().unwrap();
    assert!(
        rx.try_recv().is_err(),
        "ordinary reuse submitted a disposal"
    );
    let mut second = bytes
        .accept(WindowImageLayout {
            frame: 2,
            ..layout()
        })
        .ok()
        .unwrap();
    let picture = second
        .reference(
            EngineInstance::next().unwrap(),
            WindowImageDamage {
                rect: Rect {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                since: None,
            },
        )
        .unwrap();
    let reader = picture.clone();
    drop(second);
    drop(picture);
    assert!(rx.try_recv().is_err());
    assert_eq!(reader.bytes(), [1, 2, 3, 255]);
    let (done, completed) = sync_channel(1);
    let display = std::thread::spawn(move || {
        drop(reader);
        done.send(()).unwrap();
    });
    completed
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("display waited for worker");
    display.join().unwrap();
    assert_eq!(images.outstanding(), 1);
    assert_eq!(budget.used(), n as u64);
    assert!(budget.reserve(1).is_err());
    assert_eq!(worker.0.available.load(Ordering::Acquire), PLACES - 1);
    let reap = std::thread::spawn(move || drain(rx));
    worker.check_disposals();
    assert_eq!(images.outstanding(), 0);
    assert_eq!(budget.used(), 0);
    assert_eq!(worker.0.available.load(Ordering::Acquire), PLACES);
    drop(worker);
    reap.join().unwrap();
}

#[test]
fn sub_budgets_share_one_disposal_limit() {
    let root = ImageBudget::new(1 << 20);
    let a = root.within(8192);
    let b = root.within(8192);
    let x = a.release_place().unwrap();
    let y = b.release_place().unwrap();
    assert!(Arc::ptr_eq(&x.0, &y.0));
}

#[test]
fn every_reserved_return_fits_while_the_worker_is_stopped() {
    let _resident_slot = crate::resident_slot::resident_test_slot();
    let (worker, rx) = Worker::channel(PLACES);
    let bytes = sophia_linux_peer::ResidentPixels::extent(4).unwrap();
    let total = (PLACES * bytes) as u64;
    let budget = ImageBudget::new(total);
    let windows: Vec<_> = (0..PLACES)
        .map(|i| {
            let window = WindowImages::new(SurfaceId::new(i as u32, 1), || {});
            let charge = budget.reserve(bytes as u64).unwrap();
            let slot = window
                .reserve_resident(4, bytes, worker.reserve().unwrap(), Box::new(charge))
                .unwrap();
            let custody = slot.accept(layout()).ok().unwrap();
            (window, custody)
        })
        .collect();
    let windows: Vec<_> = windows
        .into_iter()
        .map(|(window, custody)| {
            drop(custody);
            window
        })
        .collect();
    assert_eq!(worker.take_fault(), None);
    assert!(worker.reserve().is_none());
    assert_eq!(budget.used(), total);
    assert!(windows.iter().all(|w| w.outstanding() == 1));
    // Use the exact production queue size. Drop its owner with all
    // places queued. No observer or extra test slot remains.
    let weak = Arc::downgrade(&worker.0);
    drop(worker);
    std::thread::spawn(move || drain(rx)).join().unwrap();
    assert!(weak.upgrade().is_none());
    assert_eq!(budget.used(), 0);
    assert!(windows.iter().all(|w| w.outstanding() == 0));
}

#[test]
fn the_owner_reads_the_first_fault_once_across_restarts() {
    let root = ImageBudget::new(1 << 20);
    assert!(root.take_disposal_fault().is_none());
    let old = root.within(4096);
    let ticket = old.release_place().unwrap();
    drop(old);
    ticket.0.fail(UNMAP);
    ticket.0.fail(GONE);
    drop(ticket);
    let next = root.within(4096);
    assert_eq!(next.take_disposal_fault(), Some("unmap"));
    assert!(root.take_disposal_fault().is_none());
    assert!(next.release_place().is_none());
    assert!(root.release_place().is_none());
    assert!(ImageBudget::new(4096).release_place().is_some());
}

// Only run this filter in its own process. Both controls deliberately
// leave one small allocation locked and charged until the process exits.
#[test]
#[ignore = "isolated Linux process with /proc and spare locked pages"]
fn failed_return_never_unmaps_or_credits_on_the_display_thread() {
    fn locked() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|s| s.strip_prefix("VmLck:"))
            .unwrap()
            .trim()
            .strip_suffix(" kB")
            .unwrap()
            .parse::<u64>()
            .unwrap()
            * 1024
    }
    for gone in [false, true] {
        // No place available is deliberately impossible in the real
        // queue. Use a zero-place channel, then a missing consumer.
        let (worker, rx) = Worker::channel(0);
        let mut handle = Some(rx);
        if gone {
            drop(handle.take());
        }
        let before = locked();
        let n = sophia_linux_peer::ResidentPixels::extent(4).unwrap();
        let budget = ImageBudget::new(n as u64);
        let images = WindowImages::new(SurfaceId::new(1, 1), || {});
        let debit = budget.reserve(n as u64).unwrap();
        let slot = images
            .reserve_resident(4, n, worker.reserve().unwrap(), Box::new(debit))
            .unwrap();
        let mut image = slot.accept(layout()).ok().unwrap();
        let reader = image
            .reference(
                EngineInstance::next().unwrap(),
                WindowImageDamage {
                    rect: Rect {
                        x: 0,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                    since: None,
                },
            )
            .unwrap();
        drop(image);
        let (tx, done) = sync_channel(1);
        let display = std::thread::spawn(move || {
            drop(reader);
            tx.send(()).unwrap();
        });
        done.recv_timeout(std::time::Duration::from_secs(2))
            .expect("blocked disposal");
        display.join().unwrap();
        assert_eq!(locked(), before + n as u64);
        assert_eq!(budget.used(), n as u64);
        assert_eq!(images.outstanding(), 1);
        assert!(worker.reserve().is_none());
        assert_eq!(
            worker.take_fault(),
            Some(if gone { "worker_gone" } else { "queue_full" })
        );
        worker.0.fail(UNMAP);
        assert_eq!(worker.take_fault(), None);
        assert!(worker.reserve().is_none());
        assert_eq!(Arc::strong_count(&worker.0), 1);
        drop(handle);
    }
}

fn assert_return(worker: &Worker, images: &WindowImages, budget: &ImageBudget, expected: u64) {
    assert_eq!(budget.used(), expected);
    assert_eq!(images.outstanding(), usize::from(expected != 0));
    assert_eq!(worker.0.available.load(Ordering::Acquire), PLACES);
    assert_eq!(worker.take_fault(), (expected != 0).then_some("unmap"));
    assert_eq!(worker.take_fault(), None);
    assert_eq!(worker.reserve().is_some(), expected == 0);
    assert_eq!(budget.reserve(1).is_ok(), expected == 0);
    assert_eq!(Arc::strong_count(&worker.0), 1);
}

#[test]
fn setup_credits_only_a_confirmed_rollback() {
    use crate::private_transfer::Failure;
    for unconfirmed in [false, true] {
        let (worker, _rx) = Worker::channel(PLACES);
        let images = WindowImages::new(SurfaceId::new(4, 1), || {});
        let budget = ImageBudget::new(8192);
        let debit = budget.reserve(8192).unwrap();
        let reservation = Reservation {
            _charge: Box::new(debit),
            place: images.claim().unwrap(),
        };
        let result = Locked::reserve(reservation, worker.reserve().unwrap(), || {
            Err(if unconfirmed {
                ResidentReserveError::Unreleased(std::io::ErrorKind::Other.into())
            } else {
                ResidentReserveError::Refused(std::io::ErrorKind::PermissionDenied.into())
            })
        });
        assert!(matches!(result, Err(Failure::Unbacked)));
        assert_return(
            &worker,
            &images,
            &budget,
            if unconfirmed { 8192 } else { 0 },
        );
    }
}

#[test]
fn spare_reclaimed_and_published_images_need_the_same_confirmation() {
    let _resident_slot = crate::resident_slot::resident_test_slot();
    for state in ["spare", "reclaimed", "published"] {
        for unconfirmed in [false, true] {
            let (worker, rx) = Worker::channel(PLACES);
            let images = WindowImages::new(SurfaceId::new(5, 1), || {});
            let bytes = ResidentPixels::extent(4).unwrap();
            let budget = ImageBudget::new(bytes as u64);
            let debit = budget.reserve(bytes as u64).unwrap();
            let slot = images
                .reserve_resident(4, bytes, worker.reserve().unwrap(), Box::new(debit))
                .unwrap();
            let mut locked = if state == "published" {
                drop(slot.accept(layout()).ok().unwrap());
                let Command::Return(locked) = rx.try_recv().unwrap() else {
                    panic!("expected a returned image")
                };
                locked
            } else {
                let slot = if state == "reclaimed" {
                    slot.accept(layout()).ok().unwrap().reclaim().ok().unwrap()
                } else {
                    slot
                };
                let ImageBytes::Locked(locked) = slot.bytes else {
                    panic!("expected resident storage")
                };
                locked
            };
            assert!(rx.try_recv().is_err());
            assert_eq!(budget.used(), bytes as u64);
            assert_eq!(images.outstanding(), 1);
            if unconfirmed {
                // Always release the real mapping. Supply only the failure
                // result to the same accounting step as Drop.
                locked.release_with(|pixels| {
                    pixels.release().unwrap();
                    Err(std::io::ErrorKind::Other.into())
                });
                assert!(locked.0.is_none());
                locked.release_with(|_| panic!("retried unmap"));
            }
            drop(locked);
            assert_return(
                &worker,
                &images,
                &budget,
                if unconfirmed { bytes as u64 } else { 0 },
            );
        }
    }
}
