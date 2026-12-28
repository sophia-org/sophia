use super::*;
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::net::UnixStream;

#[test]
fn mirror_heads_share_one_card_wait_and_cards_keep_the_earliest_watchdog() {
    let (a, _a_kernel) = UnixStream::pair().unwrap();
    let (b, _b_kernel) = UnixStream::pair().unwrap();
    let start = Instant::now();
    let mut wait = LiveNativeCompletionWait::default();
    wait.observe_group(
        a.as_fd(),
        [start, start + Duration::from_millis(20)].into_iter(),
        false,
    );
    wait.observe_group(
        b.as_fd(),
        [start + Duration::from_millis(10)].into_iter(),
        false,
    );
    assert_eq!(
        wait.descriptors
            .iter()
            .map(AsRawFd::as_raw_fd)
            .collect::<Vec<_>>(),
        [a.as_raw_fd(), b.as_raw_fd()]
    );
    assert!(wait.submissions);
    assert!(!wait.short_service);
    assert_eq!(wait.short_service_reasons, 0);
    assert_eq!(
        wait.deadline,
        Some(start + LIVE_PRODUCTION_PAGE_FLIP_HARD_STALL)
    );
    let mut drained = LiveNativeCompletionWait::default();
    drained.observe_group(a.as_fd(), std::iter::empty(), false);
    drained.observe_group(b.as_fd(), std::iter::empty(), false);
    assert!(drained.descriptors.is_empty());
    assert!(!drained.submissions);
    assert!(!drained.short_service);
    assert!(drained.deadline.is_none());
}

#[test]
fn callbacks_already_read_from_the_card_need_service_without_another_fd_event() {
    let (card, _kernel) = UnixStream::pair().unwrap();
    let mut wait = LiveNativeCompletionWait::default();
    wait.observe_group(card.as_fd(), std::iter::empty(), true);
    assert!(wait.short_service);
    assert_eq!(
        wait.short_service_reasons,
        native_short_service::POLLER_CALLBACKS
    );
    assert!(wait.descriptors.is_empty());
}

#[test]
fn a_signalled_fence_names_itself_as_the_short_service_reason() {
    let (fence, _signal) = UnixStream::pair().unwrap();
    let mut wait = LiveNativeCompletionWait::default();
    wait.observe_fence(fence.as_fd(), LibdrmNativeCompletionFenceStatus::Signaled);
    assert!(wait.short_service);
    assert_eq!(
        wait.short_service_reasons,
        native_short_service::FENCE_SIGNALED
    );
    assert!(wait.descriptors.is_empty());
    wait.short_if(false, native_short_service::TOPOLOGY_DRAIN);
    assert_eq!(
        wait.short_service_reasons,
        native_short_service::FENCE_SIGNALED
    );
    assert_eq!(native_short_service::NAMES.len(), 19);
    assert_eq!(native_short_service::EXPORTER_WORKER_IN_FLIGHT, 1 << 18);
}

#[test]
fn new_or_pending_fences_keep_readiness_after_a_predecessor_signalled() {
    let (fence, _signal) = UnixStream::pair().unwrap();
    for status in [
        LibdrmNativeCompletionFenceStatus::Unsupported,
        LibdrmNativeCompletionFenceStatus::Pending,
    ] {
        let mut wait = LiveNativeCompletionWait::default();
        wait.observe_fence(fence.as_fd(), status);
        assert_eq!(wait.descriptors.len(), 1);
        assert!(!wait.short_service);
    }
}

fn submitted_head(id: u32) -> LiveProductionNativeHead {
    let mut head = native_head_fixture::head(
        id,
        1,
        crate::LibdrmNativePlaneFormatCapabilities::parse(id + 200, 0, &[]),
    );
    head.submitted_at = Some(Instant::now());
    head.submissions = 1;
    head
}

#[test]
fn a_quiet_card_matches_only_its_original_owner_head_target_submission_and_read() {
    use rustix::event::{PollFd, PollFlags, poll};
    let (card, _peer) = UnixStream::pair().unwrap();
    let mut polled = [PollFd::new(&card, PollFlags::IN)];
    assert_eq!(
        poll(&mut polled, Some(&rustix::time::Timespec::default())).unwrap(),
        0
    );
    let mut heads = [submitted_head(1)];
    let subscribe = |owner, open, heads: &[LiveProductionNativeHead], reads, pending| {
        LiveNativeCardSubscription::for_submission(card.as_fd(), owner, open, heads, reads, pending)
    };
    let observe = |heads: &[LiveProductionNativeHead]| {
        subscribe(1, 2, heads, 3, 0)
            .unwrap()
            .observe(&polled)
            .unwrap()
    };
    assert!(observe(&heads).still_quiet(subscribe(1, 2, &heads, 3, 0)));
    for (owner, open, reads, pending) in [(2, 2, 3, 0), (1, 3, 3, 0), (1, 2, 4, 0), (1, 2, 3, 1)] {
        assert!(!observe(&heads).still_quiet(subscribe(owner, open, &heads, reads, pending)));
    }
    let original = observe(&heads);
    heads[0].target_generation += 1;
    assert!(!original.still_quiet(subscribe(1, 2, &heads, 3, 0)));
    let original = observe(&heads);
    heads[0].submissions += 1;
    assert!(!original.still_quiet(subscribe(1, 2, &heads, 3, 0)));
    let original = observe(&heads);
    assert!(!original.still_quiet(subscribe(1, 2, &[submitted_head(9)], 3, 0)));
    let original = observe(&heads);
    heads[0].pending_callback = Some(crate::LivePageFlipCallback {
        output: heads[0].output.id,
        head: heads[0].head,
        frame_serial: 1,
    });
    assert!(!original.still_quiet(subscribe(1, 2, &heads, 3, 0)));
    heads[0].pending_callback = None;
    let original = observe(&heads);
    heads[0].submitted_at = None;
    assert!(!original.still_quiet(subscribe(1, 2, &heads, 3, 0)));
    assert!(subscribe(1, 2, &[submitted_head(1), submitted_head(2)], 3, 0).is_none());

    let heads = [submitted_head(1)];
    assert!(
        subscribe(1, 2, &heads, 3, 0)
            .unwrap()
            .observe(&[])
            .is_none()
    );
    let (other, _peer) = UnixStream::pair().unwrap();
    let mut wrong = [PollFd::new(&other, PollFlags::IN)];
    assert_eq!(
        poll(&mut wrong, Some(&rustix::time::Timespec::default())).unwrap(),
        0
    );
    assert!(
        subscribe(1, 2, &heads, 3, 0)
            .unwrap()
            .observe(&wrong)
            .is_none()
    );
}

// The drm crate reads events from AsFd. A nonblocking socket takes the exact
// kernel-record decode and callback path without a graphics device.
struct EventSocket(UnixStream);

impl AsFd for EventSocket {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl ::drm::Device for EventSocket {}
impl ::drm::control::Device for EventSocket {}

fn drm_event(kind: u32, sequence: u32, crtc: u32) -> Vec<u8> {
    // Linux drm_event_vblank, including eight zero bytes of user_data.
    [kind, 32, 0, 0, 123, 0, sequence, crtc]
        .into_iter()
        .flat_map(u32::to_ne_bytes)
        .collect()
}

#[test]
fn a_flip_after_the_quiet_poll_wakes_the_next_wait_and_keeps_its_kernel_timestamp() {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::io::Write;
    let (card, mut kernel) = UnixStream::pair().unwrap();
    card.set_nonblocking(true).unwrap();
    let heads = [submitted_head(1)];
    let slot = crate::LibdrmNativeOutputSlot::new(1).unwrap();
    let mut reader =
        crate::NativeLibdrmPageFlipEventReader::new(EventSocket(card.try_clone().unwrap()))
            .with_crtc_routes([heads[0].selection.crtc_route(slot)]);
    let mut poller = crate::NativeLibdrmPageFlipEventPoller::new(
        crate::LibdrmNativePageFlipSource::from_authority(
            crate::LibdrmBackendFdAuthority::new(1).unwrap(),
        ),
    )
    .with_routes([crate::LibdrmNativeOutputRoute {
        slot,
        output: heads[0].output.id,
        head: heads[0].head,
    }]);
    let subscribe = |poller: &crate::NativeLibdrmPageFlipEventPoller| {
        LiveNativeCardSubscription::for_submission(
            card.as_fd(),
            1,
            2,
            &heads,
            poller.cumulative_diagnostics().read_calls,
            poller.pending_callback_count(),
        )
    };
    let mut fds = [PollFd::new(&card, PollFlags::IN)];
    assert_eq!(
        poll(&mut fds, Some(&rustix::time::Timespec::default())).unwrap(),
        0
    );
    let quiet = subscribe(&poller).unwrap().observe(&fds).unwrap();
    let crtc = heads[0].selection.crtc_id();
    kernel.write_all(&drm_event(2, 42, crtc)).unwrap();
    assert!(quiet.still_quiet(subscribe(&poller)));
    assert_eq!(poller.cumulative_diagnostics().read_calls, 0);
    assert_eq!(
        poll(&mut fds, Some(&rustix::time::Timespec::default())).unwrap(),
        1
    );
    assert!(subscribe(&poller).unwrap().observe(&fds).is_none());
    let mut callbacks = Vec::new();
    let mut times = Vec::new();
    poller.read_and_collect_page_flip_events(&mut reader, &mut callbacks, &mut times, 1, 1);
    assert_eq!(poller.cumulative_diagnostics().read_calls, 1);
    assert_eq!(callbacks.len(), 1);
    assert_eq!(callbacks[0].head, heads[0].head);
    assert_eq!(times[0].kernel_sequence, Some(42));
    assert_eq!(times[0].ust_usec, 123_000_000);

    // An unrelated VBLANK record is readable and takes the ordinary drain too.
    kernel.write_all(&drm_event(1, 43, crtc)).unwrap();
    assert_eq!(
        poll(&mut fds, Some(&rustix::time::Timespec::default())).unwrap(),
        1
    );
    assert!(subscribe(&poller).unwrap().observe(&fds).is_none());
    poller.read_and_collect_page_flip_events(&mut reader, &mut callbacks, &mut times, 1, 1);
    assert_eq!(poller.cumulative_diagnostics().read_calls, 2);
    assert_eq!(callbacks.len(), 1);
    drop(kernel);
    assert_eq!(
        poll(&mut fds, Some(&rustix::time::Timespec::default())).unwrap(),
        1
    );
    assert!(subscribe(&poller).unwrap().observe(&fds).is_none());
}

struct CursorCard(std::cell::RefCell<Option<std::io::Result<Option<std::os::fd::OwnedFd>>>>);
impl LibdrmNativeAtomicCommitDevice for CursorCard {
    fn submit_atomic_commit(
        &self,
        _: ::drm::control::AtomicCommitFlags,
        _: ::drm::control::atomic::AtomicModeReq,
    ) -> std::io::Result<()> {
        panic!("a fenced cursor must request an out fence")
    }
    fn submit_atomic_commit_with_out_fence(
        &self,
        flags: ::drm::control::AtomicCommitFlags,
        _: ::drm::control::atomic::AtomicModeReq,
        crtc: ::drm::control::crtc::Handle,
        property: ::drm::control::property::Handle,
    ) -> std::io::Result<Option<std::os::fd::OwnedFd>> {
        assert_eq!(flags, ::drm::control::AtomicCommitFlags::NONBLOCK);
        assert_eq!(u32::from(crtc), 101);
        assert_eq!(u32::from(property), 42);
        self.0
            .borrow_mut()
            .take()
            .expect("second cursor submission")
    }
}
fn submit_cursor(
    card: &CursorCard,
    head: &mut LiveProductionNativeHead,
) -> std::io::Result<LibdrmNativeAtomicCommitSubmitStatus> {
    let request =
        LibdrmNativeAtomicCommitRequest::new(::drm::control::atomic::AtomicModeReq::new())
            .without_page_flip_event()
            .blocking();
    cursor_fence::submit(
        card,
        head,
        request,
        ::drm::control::from_u32(42).unwrap(),
        None,
    )
}

#[test]
fn cursor_fence_coalesces_and_keeps_primary_and_sibling_independent() {
    use LibdrmNativeAtomicCommitSubmitStatus as Status;
    use std::io::Write;
    let mut head = native_head_fixture::head(
        1,
        1,
        LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
    );
    let other = submitted_head(2);
    let (fd, mut kernel) = UnixStream::pair().unwrap();
    let card = CursorCard(Some(Ok(Some(fd.into()))).into());
    assert_eq!(submit_cursor(&card, &mut head).unwrap(), Status::Submitted);
    assert!(head.submitted_at.is_none());
    assert!(other.cursor_flight.is_none());
    for _ in 0..32 {
        assert_eq!(submit_cursor(&card, &mut head).unwrap(), Status::WouldBlock);
    }
    let mut wait = LiveNativeCompletionWait::default();
    let flight = head.cursor_flight.as_ref().unwrap();
    wait.observe_cursor(flight);
    assert_eq!(wait.descriptors.len(), 1);
    assert!(wait.submissions && !wait.short_service);
    assert_eq!(
        wait.deadline,
        Some(flight.started + LIVE_PRODUCTION_CURSOR_FENCE_LIMIT)
    );
    assert!(!flight.ready().unwrap());
    kernel.write_all(&[1]).unwrap();
    assert!(flight.ready().unwrap());
    let newer = LibdrmNativeCursorPlacement {
        framebuffer: ::drm::control::from_u32(4).unwrap(),
        width: 16,
        height: 16,
        x: 10,
        y: 20,
    };
    assert_eq!(
        settle_pending_cursor(Some(Some(newer)), flight.placement),
        Some(Some(newer))
    );
    assert_eq!(settle_pending_cursor(Some(None), flight.placement), None);
    assert_eq!(head.retirements, 0);
}

#[test]
fn topology_waits_for_the_owner_to_settle_a_signaled_cursor_fence() {
    use std::io::Write;
    let mut head = native_head_fixture::head(
        1,
        1,
        LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
    );
    let blocker = |head: &LiveProductionNativeHead| {
        topology::heads_quiescence_blocker::<crate::RealAtomicScanoutRenderDeviceDiscovery>(
            std::slice::from_ref(head),
            &[],
        )
    };
    assert_eq!(blocker(&head), None);
    let (fd, mut kernel) = UnixStream::pair().unwrap();
    let card = CursorCard(Some(Ok(Some(fd.into()))).into());
    submit_cursor(&card, &mut head).unwrap();
    assert_eq!(blocker(&head), Some("cursor_fence"));
    kernel.write_all(&[1]).unwrap();
    assert!(head.cursor_flight.as_ref().unwrap().ready().unwrap());
    assert_eq!(blocker(&head), Some("cursor_fence"));
    head.cursor_flight = None;
    assert_eq!(blocker(&head), None);
}

#[test]
fn cursor_fence_refusals_missing_descriptor_and_timeout_do_not_grant_completion() {
    use LibdrmNativeAtomicCommitSubmitStatus as Status;
    let mut head = native_head_fixture::head(
        1,
        1,
        LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
    );
    for (kind, result) in [
        (std::io::ErrorKind::WouldBlock, Status::WouldBlock),
        (std::io::ErrorKind::Unsupported, Status::Rejected),
    ] {
        let card = CursorCard(Some(Err(kind.into())).into());
        assert_eq!(submit_cursor(&card, &mut head).unwrap(), result);
        assert!(head.cursor_flight.is_none());
    }
    let missing = CursorCard(Some(Ok(None)).into());
    assert!(submit_cursor(&missing, &mut head).is_err());
    assert!(head.cursor_flight.as_ref().unwrap().ready().is_err());
    assert_eq!(
        submit_cursor(&missing, &mut head).unwrap(),
        Status::WouldBlock
    );
    let mut next = native_head_fixture::head(
        1,
        1,
        LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
    );
    let (fd, kernel) = UnixStream::pair().unwrap();
    let card = CursorCard(Some(Ok(Some(fd.into()))).into());
    submit_cursor(&card, &mut next).unwrap();
    let flight = next.cursor_flight.as_mut().unwrap();
    flight.started -= LIVE_PRODUCTION_CURSOR_FENCE_LIMIT;
    assert!(flight.ready().is_err());
    flight.started = Instant::now();
    drop(kernel);
    assert!(flight.ready().is_err());
}

#[test]
fn only_a_missing_report_and_nothing_else_lets_a_rollback_be_given_up() {
    let lacks_only_reports = |heads: &[LiveProductionNativeHead]| {
        topology::heads_lack_only_reports::<crate::RealAtomicScanoutRenderDeviceDiscovery>(
            heads,
            &[],
        )
    };
    let idle = |id| {
        native_head_fixture::head(
            id,
            1,
            LibdrmNativePlaneFormatCapabilities::parse(201, 0, &[]),
        )
    };
    let silent = |id| {
        let mut head = submitted_head(id);
        head.submitted_sequence = Some(1);
        head
    };
    assert!(!lacks_only_reports(&[idle(1), idle(2)]), "nothing is out");
    assert!(lacks_only_reports(&[silent(1), idle(2)]));
    assert!(lacks_only_reports(&[silent(1), silent(2)]));

    let (fd, _kernel) = UnixStream::pair().unwrap();
    let card = CursorCard(Some(Ok(Some(fd.into()))).into());
    let mut busy = idle(1);
    submit_cursor(&card, &mut busy).unwrap();
    assert!(
        !lacks_only_reports(&[busy, silent(2)]),
        "the other monitor still has work of its own"
    );
}
