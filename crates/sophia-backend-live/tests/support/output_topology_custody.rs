//! Real custody and three-slot pools; only framebuffer destruction is supplied.
//! No DRM device, renderer, or physical presentation is exercised.
use super::*;
use crate::{LiveRendererFrameSlotAcquire, LiveRendererFrameSlotPool, LiveRendererFrameSlotToken};
use std::{
    cell::{Cell, RefCell},
    num::NonZeroU32,
    rc::Rc,
};

struct Slot {
    pool: Rc<RefCell<LiveRendererFrameSlotPool>>,
    token: LiveRendererFrameSlotToken,
}

impl Drop for Slot {
    fn drop(&mut self) {
        assert_eq!(
            self.pool.borrow_mut().release(self.token),
            crate::LiveRendererFrameSlotRelease::Released
        );
    }
}

fn slot(pool: &Rc<RefCell<LiveRendererFrameSlotPool>>) -> Slot {
    let LiveRendererFrameSlotAcquire::Acquired(token) = pool.borrow_mut().try_acquire() else {
        panic!("topology preparation exhausted the three-slot pool");
    };
    Slot {
        pool: pool.clone(),
        token,
    }
}

pub(super) fn submission(
    pool: &Rc<RefCell<LiveRendererFrameSlotPool>>,
    fb: u32,
) -> BoxedRenderedPrimaryPlaneScanoutSubmission {
    LiveRenderedPrimaryPlaneScanoutSubmission {
        scanout_buffer: Box::new(slot(pool)),
        correlation: None,
        primary_plane: LibdrmNativePrimaryPlaneScanoutSubmission {
            resources: LibdrmNativePrimaryPlaneResourceBundle::new(
                NonZeroU32::new(fb).unwrap().into(),
                None,
                Size {
                    width: 640,
                    height: 480,
                },
            ),
            completion_fence: None,
        },
        submitted_after_page_flip_serial: Some(3),
        layout_witness: None,
    }
}

#[derive(Default)]
pub(super) struct Device {
    pub(super) fail: Cell<bool>,
    fail_blob_once: Cell<bool>,
    pub(super) destroyed: RefCell<Vec<u32>>,
}
impl LibdrmNativePrimaryPlaneResourceDevice for Device {
    fn create_mode_blob_for_selection(
        &self,
        _: LibdrmNativePrimaryPlaneSelection,
    ) -> io::Result<u64> {
        unreachable!()
    }
    fn create_mode_blob(&self, _: ::drm::control::Mode) -> io::Result<u64> {
        unreachable!()
    }
    fn add_scanout_framebuffer_with_modifiers<B: ::drm::buffer::PlanarBuffer + ?Sized>(
        &self,
        _: &B,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn add_scanout_framebuffer_without_modifiers<B: ::drm::buffer::PlanarBuffer + ?Sized>(
        &self,
        _: &B,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn add_legacy_scanout_framebuffer<B: ::drm::buffer::Buffer + ?Sized>(
        &self,
        _: &B,
        _: u32,
        _: u32,
    ) -> io::Result<::drm::control::framebuffer::Handle> {
        unreachable!()
    }
    fn destroy_scanout_framebuffer(
        &self,
        fb: ::drm::control::framebuffer::Handle,
    ) -> io::Result<()> {
        if self.fail.get() {
            return Err(io::Error::from_raw_os_error(16));
        }
        self.destroyed.borrow_mut().push(fb.into());
        Ok(())
    }
    fn destroy_mode_blob(&self, blob: u64) -> io::Result<()> {
        assert_eq!(blob, 23);
        if self.fail_blob_once.replace(false) {
            return Err(io::Error::from_raw_os_error(16));
        }
        Ok(())
    }
}

fn callback(serial: u64) -> LivePageFlipCallbackReport {
    LivePageFlipCallbackReport {
        decision: LivePageFlipCallbackDecision::Accepted,
        event: LivePageFlipEvent {
            status: LivePageFlipEventStatus::Presented,
            frame_serial: Some(serial),
        },
    }
}

#[test]
fn capture_is_unavailable_until_matching_native_presentation_and_dies_with_custody() {
    let identity = crate::NativeFrameOwner::new().frame(
        sophia_protocol::OutputId::from_raw(7),
        sophia_engine::RenderHeadId::from_raw(17),
        3,
        12,
    );
    let lease = crate::scanout::rendered_scanout::exporter::worker::tests::capture_lease(identity);
    let correlation = lease.correlation();
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let mut frame = submission(&pool, 10);
    frame.scanout_buffer = Box::new(crate::NativeGbmRenderedScanoutOwner::Worker(lease));
    frame.correlation = Some(correlation);
    let mut custody = PersistentScanoutCustody::default();
    let device = Device::default();
    custody.accept_submission(frame).unwrap();
    assert!(custody.capture_for(identity).is_none());
    assert!(matches!(
        custody.present(&device, &callback(3), Some(identity)),
        PersistentFlipOutcome::Waiting
    ));
    assert!(custody.capture_for(identity).is_none());
    assert!(matches!(
        custody.present(&device, &callback(4), None),
        PersistentFlipOutcome::IdentityMismatch
    ));
    assert!(custody.capture_for(identity).is_none());
    assert!(matches!(
        custody.present(&device, &callback(4), Some(identity)),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert_eq!(
        custody.capture_for(identity).unwrap().image().rgba(),
        [17; 1024]
    );
    let replacement = crate::NativeFrameOwner::new().frame(
        identity.output(),
        identity.head(),
        identity.target_generation(),
        identity.frame(),
    );
    assert!(custody.capture_for(replacement).is_none());
    custody.retire_displayed(&device).unwrap();
    assert!(custody.capture_for(identity).is_none());
}

#[test]
fn a_frame_that_another_card_drew_is_captured_only_while_displayed() {
    let identity = crate::NativeFrameOwner::new().frame(
        sophia_protocol::OutputId::from_raw(7),
        sophia_engine::RenderHeadId::from_raw(17),
        3,
        12,
    );
    let lease = crate::scanout::rendered_scanout::exporter::worker::tests::capture_lease(identity);
    let correlation = lease.correlation();
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let mut frame = submission(&pool, 10);
    frame.scanout_buffer = Box::new(
        crate::DonorScanoutFrame::import_only(crate::NativeGbmRenderedScanoutOwner::Worker(lease))
            .unwrap(),
    );
    frame.correlation = Some(correlation);
    let mut custody = PersistentScanoutCustody::default();
    let device = Device::default();
    custody.accept_submission(frame).unwrap();
    assert!(custody.capture_for(identity).is_none());
    assert!(matches!(
        custody.present(&device, &callback(4), Some(identity)),
        PersistentFlipOutcome::Presented { .. }
    ));
    let capture = custody.capture_for(identity).unwrap();
    assert_eq!(capture.image().rgba(), [17; 1024]);
    custody.retire_displayed(&device).unwrap();
    assert!(custody.capture_for(identity).is_none());
}

#[test]
#[ignore = "runs with its own tracing subscriber in the retirement trace test"]
fn retirement_trace_child() {
    sophia_runtime::init_tracing(sophia_runtime::TraceLevel::Info).unwrap();
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let owner = crate::NativeFrameOwner::new();
    let frame = |number| {
        let id = owner.frame(
            sophia_protocol::OutputId::from_raw(7),
            sophia_engine::RenderHeadId::from_raw(17),
            3,
            number,
        );
        let mut payload = submission(&pool, u32::try_from(number).unwrap() + 100);
        payload.correlation = Some(crate::LiveRendererFrameCorrelation {
            native: Some(id),
            request: None,
            trace: None,
            direct_scanout: None,
        });
        (id, payload)
    };
    let (_, first) = frame(41);
    let (new, mut second) = frame(42);
    second.primary_plane.resources.mode_blob = Some(23);
    let mut custody = PersistentScanoutCustody::default();
    custody.adopt_displayed(first).unwrap();
    custody.accept_submission(second).unwrap();
    assert!(matches!(
        custody.present(&device, &callback(3), Some(new)),
        PersistentFlipOutcome::Waiting
    ));
    device.fail.set(true);
    assert!(matches!(
        custody.present(&device, &callback(4), Some(new)),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(custody.cleanup_pending());
    device.fail.set(false);
    assert!(custody.retry_cleanup(&device).unwrap().released);
    device.fail_blob_once.set(true);
    let cleanup = custody.retire_replaced_displayed(&device).unwrap().unwrap();
    assert!(
        crate::retry_rendered_primary_plane_scanout_cleanup(&device, cleanup)
            .cleanup
            .is_none()
    );
    #[cfg(feature = "experimental-sustained-panel")]
    {
        let (_, mut borrowed) = frame(43);
        borrowed.primary_plane.resources.borrowed = true;
        custody.adopt_displayed(borrowed).unwrap();
        custody.retire_displayed(&device).unwrap();
    }
    assert_eq!(*device.destroyed.borrow(), [141, 142]);
}

#[test]
fn retirement_trace_keeps_failed_removal_separate_from_flip_and_retry() {
    let run = |filter| {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--nocapture", "retirement_trace_child"])
            .env("RUST_LOG", filter)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let log = String::from_utf8(child.stdout).unwrap();
        assert!(
            child.status.success() && log.contains("1 passed"),
            "{log} {:?}",
            child.stderr
        );
        log
    };
    assert!(!run("info").contains("sophia_scanout_"));
    let log = run("info,sophia_retirement=debug");
    let rows: Vec<_> = log
        .lines()
        .filter(|l| l.contains("sophia_scanout_"))
        .collect();
    assert_eq!(
        rows.len(),
        5 + 2 * usize::from(cfg!(feature = "experimental-sustained-panel")),
        "{log}"
    );
    let owner = rows[0]
        .split_once("native_owner=")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    assert!(rows[0].ends_with(&format!("target_generation=3 native_owner={owner} native_frame=41 next_output=7 next_head=17 next_target_generation=3 next_owner={owner} next_frame=42 serial=4 serial_present=true")));
    assert!(rows[1].ends_with("native_frame=41 retry=false framebuffer=141 rmfb=failed destroy=FramebufferDestroyFailed released=false"));
    assert!(rows[2].ends_with(
        "native_frame=41 retry=true framebuffer=141 rmfb=removed destroy=Destroyed released=true"
    ));
    assert!(rows[3].ends_with(
        "native_frame=42 retry=false framebuffer=142 rmfb=removed destroy=ModeBlobDestroyFailed released=false"
    ));
    assert!(rows[4].ends_with(
        "native_frame=42 retry=true framebuffer=0 rmfb=skipped destroy=Destroyed released=true"
    ));
    #[cfg(feature = "experimental-sustained-panel")]
    {
        assert!(rows[5].ends_with(&format!(
            "sophia_scanout_borrow schema=1 output=7 head=17 target_generation=3 native_owner={owner} native_frame=43 framebuffer=143"
        )));
        assert!(rows[6].ends_with(
            "native_frame=43 retry=false framebuffer=0 rmfb=skipped destroy=Destroyed released=true"
        ));
    }
}

#[test]
fn topology_handoff_leaves_room_for_candidate_and_rollback_after_ordinary_presentation() {
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut head = PersistentScanoutCustody::default();
    let mut runtime = PersistentScanoutCustody::default();
    head.adopt_displayed(submission(&pool, 10)).unwrap();
    assert!(head.transfer_displayed_to(&mut runtime));
    assert!(head.displayed().is_none());
    assert!(device.destroyed.borrow().is_empty());
    runtime.accept_submission(submission(&pool, 11)).unwrap();
    assert!(matches!(
        runtime.present(&device, &callback(3), None),
        PersistentFlipOutcome::Waiting
    ));
    assert!(
        device.destroyed.borrow().is_empty(),
        "adoption and an old callback do not retire the on-plane owner"
    );
    assert!(matches!(
        runtime.present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert_eq!(*device.destroyed.borrow(), [10]);
    let candidate = slot(&pool);
    let rollback = slot(&pool);
    assert_eq!(
        pool.borrow_mut().try_acquire(),
        LiveRendererFrameSlotAcquire::Deferred
    );
    drop((candidate, rollback));
    assert!(
        runtime
            .retire_replaced_displayed(&device)
            .unwrap()
            .is_none()
    );
    assert_eq!(*device.destroyed.borrow(), [10, 11]);
}

#[test]
fn topology_rebind_retires_old_runtime_through_drm_and_preserves_failed_cleanup() {
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut previous = PersistentScanoutCustody::default();
    let mut head = PersistentScanoutCustody::default();
    let mut next = PersistentScanoutCustody::default();
    previous.adopt_displayed(submission(&pool, 20)).unwrap();
    head.adopt_displayed(submission(&pool, 21)).unwrap();
    // Represents a completed blocking topology commit. Failed rmfb still owns
    // its renderer slot after the old runtime has been discarded.
    device.fail.set(true);
    let cleanup = previous
        .retire_replaced_displayed(&device)
        .unwrap()
        .unwrap();
    assert!(previous.displayed().is_none());
    drop(previous);
    assert!(head.transfer_displayed_to(&mut next));
    let third = slot(&pool);
    assert_eq!(
        pool.borrow_mut().try_acquire(),
        LiveRendererFrameSlotAcquire::Deferred
    );
    device.fail.set(false);
    assert!(
        crate::retry_rendered_primary_plane_scanout_cleanup(&device, cleanup)
            .cleanup
            .is_none()
    );
    assert_eq!(*device.destroyed.borrow(), [20]);
    let available = slot(&pool);
    drop((third, available));
    assert!(next.retire_replaced_displayed(&device).unwrap().is_none());
    assert_eq!(*device.destroyed.borrow(), [20, 21]);
}

#[test]
fn topology_adoption_refusal_and_in_flight_rebind_leave_owners_untouched() {
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut head = PersistentScanoutCustody::default();
    let mut runtime = PersistentScanoutCustody::default();
    head.adopt_displayed(submission(&pool, 30)).unwrap();
    runtime.accept_submission(submission(&pool, 31)).unwrap();
    assert!(!head.transfer_displayed_to(&mut runtime));
    assert!(head.displayed().is_some());
    assert!(runtime.submitted().is_some());
    assert!(runtime.retire_replaced_displayed(&device).is_err());
    assert!(device.destroyed.borrow().is_empty());
    assert!(matches!(
        runtime.present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(
        !head.transfer_displayed_to(&mut runtime),
        "occupied destination must not drop either owner"
    );
    assert!(head.retire_replaced_displayed(&device).unwrap().is_none());
    assert!(
        runtime
            .retire_replaced_displayed(&device)
            .unwrap()
            .is_none()
    );
    assert_eq!(*device.destroyed.borrow(), [30, 31]);
}

#[test]
fn topology_transfer_keeps_predecessor_cleanup_in_the_source_ledger() {
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut head = PersistentScanoutCustody::default();
    let mut runtime = PersistentScanoutCustody::default();
    head.adopt_displayed(submission(&pool, 40)).unwrap();
    device.fail.set(true);
    assert!(!head.retire_displayed(&device).unwrap().unwrap().released);
    head.adopt_displayed(submission(&pool, 41)).unwrap();
    assert!(head.transfer_displayed_to(&mut runtime));
    assert!(head.cleanup_pending());
    assert!(head.displayed().is_none());
    assert!(runtime.displayed().is_some());
    device.fail.set(false);
    assert!(head.retry_cleanup(&device).unwrap().released);
    assert_eq!(*device.destroyed.borrow(), [40]);
    let candidate = slot(&pool);
    let rollback = slot(&pool);
    drop((candidate, rollback));
    assert!(
        runtime
            .retire_replaced_displayed(&device)
            .unwrap()
            .is_none()
    );
    assert_eq!(*device.destroyed.borrow(), [40, 41]);
}

#[test]
fn retiring_a_signalled_fence_removes_it_before_displayed_custody() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut custody = PersistentScanoutCustody::default();
    let (fence, mut signal) = UnixStream::pair().unwrap();
    signal.write_all(b"done").unwrap();
    let mut frame = submission(&pool, 20);
    frame.primary_plane.completion_fence = Some(fence.into());
    custody.accept_submission(frame).unwrap();
    assert!(custody.submitted().unwrap().completion_fence().is_some());
    assert!(matches!(
        custody.present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(custody.submitted().is_none());
    assert!(
        custody.displayed().unwrap().completion_fence().is_none(),
        "a signalled sync_file stays readable until closed; never carry it into an idle wait"
    );
    assert!(!custody.cleanup_pending());
}

#[test]
fn a_signalled_fence_with_a_refused_callback_uses_bounded_service() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    let pool = Rc::new(RefCell::new(LiveRendererFrameSlotPool::new()));
    let device = Device::default();
    let mut custody = PersistentScanoutCustody::default();
    let (fence, mut signal) = UnixStream::pair().unwrap();
    signal.write_all(b"done").unwrap();
    let mut frame = submission(&pool, 21);
    frame.primary_plane.completion_fence = Some(fence.into());
    custody.accept_submission(frame).unwrap();
    // Serial 3 is at the submission baseline, so the callback cannot retire it.
    assert!(matches!(
        custody.present(&device, &callback(3), None),
        PersistentFlipOutcome::Waiting
    ));
    let submitted = custody.submitted().unwrap();
    let observed = submitted.completion_fence_status().unwrap();
    assert_eq!(observed, LibdrmNativeCompletionFenceStatus::Signaled);
    let mut wait = crate::LiveNativeCompletionWait::default();
    wait.observe_fence(submitted.completion_fence().unwrap(), observed);
    assert!(
        wait.descriptors.is_empty(),
        "a refused signalled fence must not spin poll"
    );
    assert!(wait.short_service);
    drop(wait);
    assert!(custody.displayed().is_none());
    assert!(matches!(
        custody.present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(custody.displayed().unwrap().completion_fence().is_none());
}

#[test]
fn another_heads_progress_cannot_signal_or_release_a_pending_fence() {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    let device = Device::default();
    let pools = [
        Rc::new(RefCell::new(LiveRendererFrameSlotPool::new())),
        Rc::new(RefCell::new(LiveRendererFrameSlotPool::new())),
    ];
    let mut heads: [PersistentScanoutCustody; 2] = Default::default();
    let mut signals = Vec::new();
    for (index, head) in heads.iter_mut().enumerate() {
        let (fence, signal) = UnixStream::pair().unwrap();
        let mut frame = submission(&pools[index], 30 + index as u32);
        frame.primary_plane.completion_fence = Some(fence.into());
        head.accept_submission(frame).unwrap();
        signals.push(signal);
    }
    signals[1].write_all(b"ready").unwrap();
    assert_eq!(
        heads[1]
            .submitted()
            .unwrap()
            .completion_fence_status()
            .unwrap(),
        LibdrmNativeCompletionFenceStatus::Signaled
    );
    assert!(matches!(
        heads[1].present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(
        heads[1]
            .retire_displayed(&device)
            .unwrap()
            .unwrap()
            .released
    );
    assert_eq!(*device.destroyed.borrow(), [31]);

    // Repeated inspection and other-head cleanup leave the delayed head's
    // descriptor and submission intact. Readiness is not a retirement proof.
    for _ in 0..3 {
        let submitted = heads[0].submitted().unwrap();
        let status = submitted.completion_fence_status().unwrap();
        assert_eq!(status, LibdrmNativeCompletionFenceStatus::Pending);
        let mut wait = crate::LiveNativeCompletionWait::default();
        wait.observe_fence(submitted.completion_fence().unwrap(), status);
        assert_eq!(wait.descriptors.len(), 1);
        assert!(!wait.short_service);
        assert!(heads[0].displayed().is_none());
        assert_eq!(*device.destroyed.borrow(), [31]);
    }
    // The same retained fd sees a later signal, without cancellation, detach,
    // replacement or framebuffer destruction making it ready first.
    signals[0].write_all(b"late").unwrap();
    assert_eq!(
        heads[0]
            .submitted()
            .unwrap()
            .completion_fence_status()
            .unwrap(),
        LibdrmNativeCompletionFenceStatus::Signaled
    );
    assert!(matches!(
        heads[0].present(&device, &callback(4), None),
        PersistentFlipOutcome::Presented { .. }
    ));
    assert!(heads[0].submitted().is_none());
    assert!(heads[0].displayed().unwrap().completion_fence().is_none());
    assert!(
        heads[0]
            .retire_displayed(&device)
            .unwrap()
            .unwrap()
            .released
    );
    assert_eq!(*device.destroyed.borrow(), [31, 30]);
}
