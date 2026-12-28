//! Real custody and a pipe as completion fence; only the removal of
//! framebuffers is supplied. No DRM device is exercised.

use super::PersistentScanoutCustody;
use super::topology_tests::{Device, submission};
use crate::LiveRendererFrameSlotPool;
use std::{cell::RefCell, io::Write as _, os::unix::net::UnixStream, rc::Rc};

/// A monitor that shows framebuffer 10 while 11 waits for its report.
fn silent(pool: &Rc<RefCell<LiveRendererFrameSlotPool>>) -> (PersistentScanoutCustody, UnixStream) {
    let (report, fence) = UnixStream::pair().unwrap();
    let mut custody = PersistentScanoutCustody::default();
    custody.adopt_displayed(submission(pool, 10)).unwrap();
    let mut late = submission(pool, 11);
    late.primary_plane.completion_fence = Some(fence.into());
    custody.accept_submission(late).unwrap();
    (custody, report)
}

fn pool() -> Rc<RefCell<LiveRendererFrameSlotPool>> {
    Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()))
}

#[test]
fn nothing_is_released_before_the_report_and_everything_once_after_it() {
    let pool = pool();
    let device = Device::default();
    let (mut custody, mut report) = silent(&pool);
    for _ in 0..3 {
        assert!(!custody.release_reported(&device));
    }
    assert!(device.destroyed.borrow().is_empty());

    report.write_all(&[1]).unwrap();
    assert!(custody.release_reported(&device));
    let mut destroyed = device.destroyed.borrow().clone();
    destroyed.sort_unstable();
    assert_eq!(destroyed, [10, 11]);

    // The same report seen again releases nothing twice.
    assert!(custody.release_reported(&device));
    assert_eq!(device.destroyed.borrow().len(), 2);
}

#[test]
fn a_picture_without_a_fence_is_never_taken_as_reported() {
    let pool = pool();
    let device = Device::default();
    let mut custody = PersistentScanoutCustody::default();
    custody.accept_submission(submission(&pool, 11)).unwrap();
    assert!(!custody.release_reported(&device));
    assert!(device.destroyed.borrow().is_empty());
}

#[test]
fn a_refused_release_is_tried_again() {
    let pool = pool();
    let device = Device::default();
    let (mut custody, mut report) = silent(&pool);
    report.write_all(&[1]).unwrap();
    device.fail.set(true);
    assert!(!custody.release_reported(&device));
    device.fail.set(false);
    while !custody.release_reported(&device) {}
    assert_eq!(device.destroyed.borrow().len(), 2);
}

#[test]
fn only_custody_with_the_submission_goes_aside_and_only_if_the_other_is_empty() {
    let empty = PersistentScanoutCustody::default;
    let (pool, second) = (pool(), pool());
    let (mut late, _report) = silent(&pool);
    assert_eq!(late.alone_has_submission(&empty()), Some(true));
    assert_eq!(empty().alone_has_submission(&late), Some(false));
    assert_eq!(empty().alone_has_submission(&empty()), None);

    let mut shown = empty();
    shown.adopt_displayed(submission(&second, 12)).unwrap();
    assert_eq!(late.alone_has_submission(&shown), None);
    assert_eq!(shown.alone_has_submission(&late), None);
    assert_eq!(shown.alone_has_submission(&empty()), None);
    shown.accept_submission(submission(&second, 13)).unwrap();
    assert_eq!(late.alone_has_submission(&shown), None, "both wait");

    let device = Device::default();
    late.discard_submitted(&device);
    assert_eq!(late.alone_has_submission(&empty()), None);
}

#[test]
fn a_change_given_up_before_its_apply_releases_only_its_own_copy() {
    let pool = pool();
    let device = Device::default();
    // Nothing was applied: 10 is still on the screen and 11 waits.
    let (mut custody, mut report) = silent(&pool);
    // Cancelling a prepared copy destroys the resources it owns.
    let prepared = submission(&pool, 20);
    let cancelled =
        crate::destroy_native_primary_plane_resources(&device, prepared.primary_plane.resources);
    assert!(cancelled.cleanup.is_none());
    assert_eq!(*device.destroyed.borrow(), [20]);
    assert!(!custody.release_reported(&device));
    assert_eq!(*device.destroyed.borrow(), [20]);

    report.write_all(&[1]).unwrap();
    assert!(custody.release_reported(&device));
    let mut destroyed = device.destroyed.borrow().clone();
    destroyed.sort_unstable();
    assert_eq!(destroyed, [10, 11, 20]);
}
