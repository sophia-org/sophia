#![cfg(test)]

use super::*;
use crate::{
    LibdrmNativePlaneFormatSnapshot as Snapshot, LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
    LibdrmNativePrimaryPlaneFramebufferCreateDetail as Created, LibdrmNativePrimaryPlaneSelection,
    create_native_primary_plane_resources_from_dma_bufs,
    drm::framebuffer_test_device::{DCC, Device, SIZE, descriptor},
};
use crate::{
    LiveKmsScanoutTargetStatus, LivePageFlipCallbackDecision, LivePageFlipCallbackReport,
    LivePageFlipEvent, LivePageFlipEventStatus, LiveRenderedPrimaryPlaneScanoutPrepareResult,
    LiveRenderedPrimaryPlaneScanoutSubmission, LiveRenderedScanoutBufferExporter,
    LiveRenderedScanoutBufferPrimeSource, LiveRenderedScanoutDmaBufFds,
    prepare_rendered_primary_plane_scanout_from_target_and_selection_with as prepare,
    retire_rendered_primary_plane_scanout_after_page_flip as retire,
    retry_rendered_primary_plane_scanout_cleanup as retry,
    submit_prepared_rendered_primary_plane_scanout as submit,
};
use DonorFrameRefusal as Refusal;
use LiveScanoutRefusalReason as Reason;
use sophia_protocol::DRM_FORMAT_ARGB8888;

/// IN_FORMATS with XRGB8888 in bit 0 and ARGB8888 in bit 1 of each row.
fn plane(layouts: &[(u64, u64)]) -> Snapshot {
    let mut blob = vec![0; 32 + layouts.len() * 24];
    for (offset, value) in [
        (0, 1),
        (8, 2),
        (12, 24),
        (16, layouts.len() as u32),
        (20, 32),
        (24, DRM_FORMAT_XRGB8888),
        (28, DRM_FORMAT_ARGB8888),
    ] {
        blob[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
    for (index, (formats, modifier)) in layouts.iter().enumerate() {
        let row = 32 + index * 24;
        blob[row..row + 8].copy_from_slice(&formats.to_ne_bytes());
        blob[row + 16..row + 24].copy_from_slice(&modifier.to_ne_bytes());
    }
    Snapshot::parse(13, 77, &blob)
}

#[test]
fn a_plan_asks_for_linear_even_where_the_plane_prefers_another_layout() {
    for layouts in [vec![(1, LINEAR)], vec![(3, DCC), (3, LINEAR)]] {
        let plan = DonorFramePlan::new(&plane(&layouts), None).unwrap();
        assert_eq!(plan.modifiers(), [LINEAR]);
    }
}

#[test]
fn a_plane_without_linear_xrgb_has_no_plan() {
    // Tiled only, and linear for the other format only.
    for layouts in [vec![(3, DCC)], vec![(2, LINEAR), (1, DCC)], vec![]] {
        for modifiers in [None, Some(false), Some(true)] {
            assert_eq!(
                DonorFramePlan::new(&plane(&layouts), modifiers),
                Err(Refusal::LinearUnsupported)
            );
        }
    }
}

#[test]
fn a_missing_list_is_linear_only_on_a_card_known_to_have_no_modifiers() {
    let absent = Snapshot::unavailable(13, Unknown::Unavailable);
    assert!(DonorFramePlan::new(&absent, Some(false)).is_ok());
    for modifiers in [None, Some(true)] {
        assert_eq!(
            DonorFramePlan::new(&absent, modifiers),
            Err(Refusal::LayoutUnknown)
        );
    }
    for reason in [Unknown::ReadFailed, Unknown::Malformed] {
        let unread = Snapshot::unavailable(13, reason);
        assert_eq!(
            DonorFramePlan::new(&unread, Some(false)),
            Err(Refusal::LayoutUnknown)
        );
    }
}

#[test]
fn only_the_planned_linear_frame_is_admitted() {
    let plan = DonorFramePlan::new(&plane(&[(1, LINEAR)]), None).unwrap();
    let good = descriptor(LINEAR);
    let donor_handle = LiveRendererScanoutBufferDescriptor {
        gem_handle: 41,
        plane_handles: [41, 0, 0, 0],
        ..good
    };
    // The donor's handle number never reaches the display card.
    assert_eq!(plan.admit(SIZE, &donor_handle), Ok(good));
    let frame = |size, format, pitch, modifier| {
        LiveRendererScanoutBufferDescriptor::for_imported_dma_buf_planes(
            size,
            format,
            1,
            [pitch, 0, 0, 0],
            [0; 4],
            modifier,
        )
    };
    let half = Size {
        width: 960,
        height: 540,
    };
    for (refused, reason) in [
        (descriptor(DCC), Refusal::NotLinear),
        // What the renderer's own fallback returns.
        (frame(SIZE, good.format, 7680, None), Refusal::NotLinear),
        (
            frame(half, good.format, 3840, Some(LINEAR)),
            Refusal::SizeMismatch,
        ),
        (
            frame(SIZE, DRM_FORMAT_ARGB8888, 7680, Some(LINEAR)),
            Refusal::FormatMismatch,
        ),
        (
            frame(SIZE, good.format, 7676, Some(LINEAR)),
            Refusal::InvalidFrame,
        ),
    ] {
        assert_eq!(plan.admit(SIZE, &refused), Err(reason), "{refused:?}");
    }
}

fn selection() -> LibdrmNativePrimaryPlaneSelection {
    LibdrmNativePrimaryPlaneSelection::new(
        ::drm::control::from_u32(11).unwrap(),
        ::drm::control::from_u32(12).unwrap(),
        ::drm::control::from_u32(13).unwrap(),
        SIZE,
        None,
    )
}

/// The display card imports the donor's file, and never sees a donor handle.
#[test]
fn an_admitted_frame_takes_the_existing_import_path_on_the_display_card() {
    let selection = selection();
    let frame = descriptor(LINEAR);
    for (modifiers, call, detail) in [
        (None, "explicit", Created::CreatedWithAddFb2Modifiers),
        (Some(false), "implicit", Created::CreatedWithAddFb2),
    ] {
        let card = Device::new();
        card.modifiers_supported.set(modifiers);
        card.framebuffer_calls.replace(Some(Vec::new()));
        DonorFramePlan::new(&plane(&[(1, LINEAR)]), modifiers)
            .unwrap()
            .admit(SIZE, &frame)
            .unwrap();
        let file = std::fs::File::open("/dev/null").unwrap();
        let created = create_native_primary_plane_resources_from_dma_bufs(
            &card,
            selection,
            frame,
            [Some(file.into()), None, None, None],
        );
        assert_eq!(created.framebuffer, Some(detail));
        assert!(created.resources.is_some());
        assert_eq!(card.imports.get(), 1);
        assert_eq!(*card.framebuffer_calls.borrow(), Some(vec![call]));
    }
    // A card that cannot import it has no framebuffer, and nothing is left.
    let card = Device::new();
    card.import_failure.set(Some(1));
    let file = std::fs::File::open("/dev/null").unwrap();
    let refused = create_native_primary_plane_resources_from_dma_bufs(
        &card,
        selection,
        frame,
        [Some(file.into()), None, None, None],
    );
    assert!(refused.resources.is_none() && refused.cleanup.is_none());
    assert_eq!(card.addfb_calls.get(), 0);
}

/// Stands for the renderer's slot: dropped is given back.
#[derive(Debug)]
struct Slot {
    import_only: bool,
    released: std::rc::Rc<std::cell::Cell<usize>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.released.set(self.released.get() + 1);
    }
}

impl LiveRenderedScanoutBufferPrimeSource for Slot {
    fn shares_kms_drm_file(&self) -> bool {
        !self.import_only
    }

    fn export_scanout_dma_buf_fds(&self) -> std::io::Result<Option<LiveRenderedScanoutDmaBufFds>> {
        let file = std::fs::File::open("/dev/null")?.into();
        Ok(Some(LiveRenderedScanoutDmaBufFds::new_for_test(
            [Some(file), None, None, None],
            1,
        )))
    }
}

/// A donor that returns `frame` with its own GEM handle in it.
struct Donor {
    frame: LiveRendererScanoutBufferDescriptor,
    released: std::rc::Rc<std::cell::Cell<usize>>,
}

impl Donor {
    fn new(modifier: u64) -> Self {
        let frame = descriptor(modifier);
        Self {
            // Every plane has a handle, so the layout is all that is wrong.
            frame: LiveRendererScanoutBufferDescriptor {
                gem_handle: 41,
                plane_handles: frame.plane_handles.map(|handle| handle.min(1) * 41),
                ..frame
            },
            released: Default::default(),
        }
    }

    fn prepare(&mut self, card: &Device) -> LiveRenderedPrimaryPlaneScanoutPrepareResult<Slot> {
        card.rejected_descriptor.set(descriptor(DCC));
        prepare(
            LiveKmsScanoutTargetStatus::Ready,
            Some(crate::LiveGbmEglFrameTargetRecord::new(SIZE)),
            crate::LibdrmNativePrimaryPlaneSelectionResult {
                status: crate::LibdrmNativePrimaryPlaneSelectionStatus::Selected,
                selection: Some(selection()),
            },
            None,
            card,
            self,
        )
    }

    /// As at startup, where the screen's mode is set too.
    fn prepare_start(
        &mut self,
        card: &Device,
    ) -> LiveRenderedPrimaryPlaneScanoutPrepareResult<Slot> {
        crate::prepare_rendered_primary_plane_topology_head_from_target_and_selection_with(
            LiveKmsScanoutTargetStatus::Ready,
            Some(crate::LiveGbmEglFrameTargetRecord::new(SIZE)),
            crate::LibdrmNativePrimaryPlaneSelectionResult {
                status: crate::LibdrmNativePrimaryPlaneSelectionStatus::Selected,
                selection: Some(selection()),
            },
            None,
            card,
            self,
        )
    }

    fn submit(&mut self, card: &Device) -> LiveRenderedPrimaryPlaneScanoutSubmission<Slot> {
        let prepared = self.prepare(card).prepared.expect("an importable frame");
        submit(card, prepared)
            .submission
            .expect("an accepted commit")
    }
}

impl LiveRenderedScanoutBufferExporter for Donor {
    type Owner = Slot;

    fn export_rendered_scanout_buffer(
        &mut self,
        target: crate::LiveGbmEglFrameTargetRecord,
    ) -> LiveRenderedScanoutBufferExport<Slot> {
        let rendered = LiveRenderedScanoutBufferExport::new(
            LiveRendererScanoutBufferExportStatus::Exported,
            LiveRendererScanoutBufferExportDetail::Exported,
            Some(self.frame),
            Some(Slot {
                import_only: false,
                released: self.released.clone(),
            }),
        );
        DonorFramePlan::new(&plane(&[(1, LINEAR)]), None)
            .unwrap()
            .admit_export(target.size, rendered, |mut slot| {
                slot.import_only = true;
                Some(slot)
            })
    }
}

fn flip(serial: u64) -> LivePageFlipCallbackReport {
    LivePageFlipCallbackReport {
        decision: LivePageFlipCallbackDecision::Accepted,
        event: LivePageFlipEvent {
            status: LivePageFlipEventStatus::Presented,
            frame_serial: Some(serial),
        },
    }
}

#[test]
fn a_presented_donor_frame_holds_its_slot_until_it_retires() {
    let card = Device::new();
    let mut donor = Donor::new(LINEAR);
    let shown = donor.submit(&card);
    assert_eq!(card.imports.get(), 1);
    assert_eq!(donor.released.get(), 0);
    let retired = retire(&card, shown, &flip(1));
    assert!(retired.cleanup.is_none());
    drop(retired);
    // The handle that the card imported, and not the donor's 41.
    assert_eq!(*card.closed.borrow(), [200]);
    assert_eq!(*card.destroyed.borrow(), [100]);
    assert_eq!(donor.released.get(), 1);
}

#[test]
fn a_tiled_donor_frame_is_never_imported() {
    let card = Device::new();
    let mut donor = Donor::new(DCC);
    assert!(donor.frame.is_valid_scanout_buffer());
    let refused = donor.prepare(&card);
    assert!(refused.prepared.is_none() && refused.cleanup.is_none());
    assert_eq!(
        refused.export_detail,
        Some(LiveRendererScanoutBufferExportDetail::InvalidBufferDescriptor)
    );
    assert_eq!(refusal(&refused), (Reason::DonorNotLinear, None, None));
    assert_eq!((card.imports.get(), card.addfb_calls.get()), (0, 0));
    assert_eq!(donor.released.get(), 1);
}

#[test]
fn a_refused_import_gives_the_slot_back_and_leaves_nothing_on_the_card() {
    let card = Device::new();
    card.import_failure.set(Some(1));
    let mut donor = Donor::new(LINEAR);
    let refused = donor.prepare(&card);
    assert!(refused.prepared.is_none() && refused.cleanup.is_none());
    assert_eq!(
        refused.resources,
        Some(crate::LibdrmNativePrimaryPlaneResourceCreateStatus::BufferImportFailed)
    );
    assert_eq!(
        refusal(&refused),
        (Reason::BufferImportFailed, None, Some(22))
    );
    assert_eq!(card.addfb_calls.get(), 0);
    assert!(card.closed.borrow().is_empty() && card.destroyed.borrow().is_empty());
    assert_eq!(donor.released.get(), 1);
}

#[test]
fn a_refused_commit_closes_only_the_imported_handle() {
    let card = Device::new();
    card.test_errno.set(Some(22));
    let mut donor = Donor::new(LINEAR);
    let prepared = donor.prepare(&card).prepared.unwrap();
    let refused = submit(&card, prepared);
    assert!(refused.submission.is_none() && refused.cleanup.is_none());
    drop(refused);
    assert_eq!(*card.closed.borrow(), [200]);
    assert_eq!(*card.destroyed.borrow(), [100]);
    assert_eq!(donor.released.get(), 1);
}

#[test]
fn a_slot_outlives_a_cleanup_that_fails() {
    let card = Device::new();
    let mut donor = Donor::new(LINEAR);
    let shown = donor.submit(&card);
    card.close_failure.set(true);
    let owed = retire(&card, shown, &flip(1)).cleanup.expect("still open");
    assert_eq!(donor.released.get(), 0);
    card.close_failure.set(false);
    assert!(retry(&card, owed).cleanup.is_none());
    assert_eq!(*card.closed.borrow(), [200]);
    assert_eq!(donor.released.get(), 1);
}

fn refusal(
    result: &LiveRenderedPrimaryPlaneScanoutPrepareResult<Slot>,
) -> (
    Reason,
    Option<LiveRendererScanoutBufferExportDetail>,
    Option<i32>,
) {
    let refusal = result.refusal().expect("a refused preparation");
    (refusal.reason, refusal.detail, refusal.errno)
}

#[test]
fn each_refusing_call_names_its_step_and_its_error_number() {
    let card = Device::new();
    assert!(Donor::new(LINEAR).prepare_start(&card).refusal().is_none());

    let card = Device::new();
    card.property_errno.set(Some(13));
    assert_eq!(
        refusal(&Donor::new(LINEAR).prepare_start(&card)),
        (Reason::PropertyReadFailed, None, Some(13))
    );

    // The kernel's "invalid argument" has the same kind as a missing mode.
    for (errno, reason) in [
        (22, Reason::ModeRefused),
        (12, Reason::ModeBlobCreateFailed),
    ] {
        let card = Device::new();
        card.mode_blob_errno.set(Some(errno));
        assert_eq!(
            refusal(&Donor::new(LINEAR).prepare_start(&card)),
            (reason, None, Some(errno))
        );
        assert_eq!(*card.closed.borrow(), [200]);
    }

    let card = Device::new();
    card.modifiers_supported.set(Some(false));
    card.framebuffer_calls.replace(Some(Vec::new()));
    card.implicit_errno.set(Some(2));
    card.legacy_errno.set(Some(12));
    // The first refusal is kept, and the same calls are still made.
    assert_eq!(
        refusal(&Donor::new(LINEAR).prepare_start(&card)),
        (Reason::FramebufferCreateFailed, None, Some(2))
    );
    assert_eq!(
        *card.framebuffer_calls.borrow(),
        Some(vec!["implicit", "legacy"])
    );
}

#[test]
fn a_frame_without_files_or_from_a_failed_renderer_names_that_step() {
    use crate::LiveRenderedPrimaryPlaneScanoutPrepareStatus as Status;
    let card = Device::new();
    card.import_failure.set(Some(1));
    let mut result = Donor::new(LINEAR).prepare(&card);
    result.status = Status::ScanoutExportFailed;
    result.export_detail = Some(LiveRendererScanoutBufferExportDetail::InvalidBufferDescriptor);
    result.errno = Some(24);
    assert_eq!(
        refusal(&result),
        (Reason::BufferExportFailed, None, Some(24))
    );
    result.export = Some(LiveRendererScanoutBufferExportStatus::Degraded);
    result.export_detail = Some(LiveRendererScanoutBufferExportDetail::EglSwapBuffersFailed);
    assert_eq!(
        refusal(&result),
        (
            Reason::RendererExportFailed,
            Some(LiveRendererScanoutBufferExportDetail::EglSwapBuffersFailed),
            None
        )
    );
    result.status = Status::ScanoutExportPending;
    assert!(result.refusal().is_none());
}
