//! The exporter as the scanout pipeline sees it.
//!
//! Split from `discovery.rs`, which owns the exporter's state and the long
//! export procedure itself. What lives here is the trait boundary: the
//! episode bookkeeping the pipeline drives, and the timing wrapper that
//! files each export under the path it actually took.
//!
//! Kept apart because the procedure and the boundary change for different
//! reasons -- one when the fallback ladder does, the other when the pipeline
//! asks the exporter something new.

use super::discovery::NativeGbmRenderedScanoutBufferDiscoveryExporter;
use super::{LiveRenderedScanoutBufferExport, LiveRenderedScanoutBufferExporter};
use crate::api::*;

#[cfg(all(feature = "libdrm-events", feature = "gbm-probe"))]
impl<R> LiveRenderedScanoutBufferExporter for NativeGbmRenderedScanoutBufferDiscoveryExporter<R>
where
    R: RenderDeviceDiscoveryBackend,
{
    type Owner = NativeGbmRenderedScanoutOwner;

    #[cfg(feature = "experimental-panel-overlay-flip")]
    fn prepare_panel_trial(
        &mut self,
        prepared: &mut crate::LivePreparedRenderedPrimaryPlaneScanout<Self::Owner>,
    ) {
        self.panel_trial.prepare(prepared);
    }

    #[cfg(feature = "experimental-sustained-panel")]
    fn allow_panel_export(&mut self, on: bool) {
        self.panel_trial.submitting = on;
    }
    #[cfg(feature = "experimental-sustained-panel")]
    fn panel_submitted(&mut self, ok: bool) -> bool {
        let Some(frame) = self.panel_fallback.take() else {
            if ok {
                self.panel_repaint = false;
            }
            return false;
        };
        if ok {
            self.panel_counts[1] += 1;
            self.panel_repaint = true;
        } else {
            self.panel_counts[2] += 1;
            self.panel_trial.refused = true;
            self.requeue_pending_frame(frame);
        }
        let n = self.panel_counts[0];
        if n <= 2 || n.is_multiple_of(256) || !ok {
            tracing::info!(
                "sophia_sustained_panel exports={} flips={} fallbacks={} worker_jobs={}",
                n,
                self.panel_counts[1],
                self.panel_counts[2],
                self.panel_counts[3]
            );
        }
        true
    }

    fn direct_scanout_test_required(&self) -> bool {
        !self.direct_scanout_tested
    }

    fn record_direct_scanout_test(&mut self, accepted: bool) {
        self.direct_scanout_tests = self.direct_scanout_tests.saturating_add(1);
        self.record_direct_scanout_episode(
            if accepted {
                "test_passed"
            } else {
                "test_rejected"
            },
            self.outstanding_direct_generation(),
            "none",
        );
        if accepted {
            self.direct_scanout_tested = true;
        } else {
            self.direct_scanout_test_rejections =
                self.direct_scanout_test_rejections.saturating_add(1);
            self.direct_scanout_tested = false;
        }
    }

    fn record_direct_scanout_test_result(&mut self, report: crate::LibdrmNativeAtomicTestReport) {
        self.record_direct_scanout_test(
            report.status == crate::LibdrmNativeAtomicCommitSubmitStatus::Submitted,
        );
        if report.status == crate::LibdrmNativeAtomicCommitSubmitStatus::Rejected {
            self.capture_layout_probe_source(None);
        }
        tracing::info!(
            target: "sophia_scanout_evidence",
            "sophia_live_atomic_test schema=1 output={} scene_generation={} status={:?} errno={} request_scope={:?} nonblocking={} allow_modeset={}",
            self.output.raw(),
            self.outstanding_direct_generation(),
            report.status,
            report
                .raw_os_error
                .map_or_else(|| "none".to_owned(), |errno| errno.to_string()),
            report.request_scope,
            report.commit_flags.nonblocking,
            report.commit_flags.allow_modeset,
        );
    }

    fn record_direct_scanout_framebuffer_rejection(
        &mut self,
        rejection: crate::LibdrmNativeFramebufferRejection,
    ) {
        if !self.direct_scanout_outstanding() {
            return;
        }
        if rejection.raw_os_error() == Some(22)
            && rejection.error_kind() == std::io::ErrorKind::InvalidInput
        {
            self.capture_layout_probe_source(Some(rejection.descriptor()));
        }
        let now = std::time::Instant::now();
        if self
            .layout_probe
            .last_framebuffer_report
            .is_some_and(|last| now.duration_since(last) < std::time::Duration::from_secs(1))
        {
            return;
        }
        self.layout_probe.last_framebuffer_report = Some(now);
        tracing::info!(
            target: "sophia_scanout_evidence",
            "sophia_live_layout_probe schema=3 status=FramebufferRejected original_stage=Framebuffer output={} scene_generation={} format={} original_modifier={} original_errno={}",
            self.output.raw(),
            self.outstanding_direct_generation(),
            rejection.descriptor().format,
            rejection.descriptor().modifier.unwrap_or(sophia_protocol::DRM_FORMAT_MOD_INVALID),
            rejection.raw_os_error().map_or_else(|| "none".to_owned(), |errno| errno.to_string()),
        );
    }

    fn layout_probe_cleanup(
        &mut self,
    ) -> Option<&mut Option<crate::LiveRenderedPrimaryPlaneScanoutCleanup<Self::Owner>>> {
        Some(&mut self.layout_probe.cleanup)
    }

    fn take_layout_probe_source(
        &mut self,
        completed: Option<super::LiveRendererFrameCorrelation>,
        descriptor: sophia_renderer_live::LiveRendererScanoutBufferDescriptor,
    ) -> Option<super::LiveScanoutLayoutProbeSource<Self::Owner>> {
        self.take_layout_source(completed, descriptor)
    }

    fn record_layout_probe(&mut self, report: crate::LiveScanoutLayoutProbeReport) {
        let status = |test: Option<crate::LibdrmNativeAtomicTestReport>| match test {
            None => "none",
            Some(test) => match test.status {
                crate::LibdrmNativeAtomicCommitSubmitStatus::Submitted => "Submitted",
                crate::LibdrmNativeAtomicCommitSubmitStatus::WouldBlock => "WouldBlock",
                crate::LibdrmNativeAtomicCommitSubmitStatus::Rejected => "Rejected",
            },
        };
        let errno = |test: Option<crate::LibdrmNativeAtomicTestReport>| {
            test.and_then(|test| test.raw_os_error)
                .map_or_else(|| "none".to_owned(), |errno| errno.to_string())
        };
        let (original_stage, original_status, original_errno) = match report.tests.original {
            Some(crate::LiveScanoutLayoutOriginalTest::Atomic(original)) => {
                ("Atomic", status(Some(original)), errno(Some(original)))
            }
            Some(crate::LiveScanoutLayoutOriginalTest::Framebuffer { raw_os_error, .. }) => (
                "Framebuffer",
                "Rejected",
                raw_os_error.map_or_else(|| "none".to_owned(), |value| value.to_string()),
            ),
            None => ("Atomic", "none", "none".to_owned()),
        };
        tracing::info!(
            target: "sophia_scanout_evidence",
            "sophia_live_layout_probe schema=3 output={} scene_generation={} source_image={} status={:?} original_stage={} original_status={} alternative_status={} original_errno={} alternative_errno={} format={} original_modifier={} alternative_modifier={}",
            self.output.raw(),
            report
                .original
                .trace
                .map_or(0, |trace| trace.scene_generation),
            report.source_image.raw(),
            report.tests.status,
            original_stage,
            original_status,
            status(report.tests.alternative),
            original_errno,
            errno(report.tests.alternative),
            report.format,
            report.original_modifier,
            report.alternative_modifier,
        );
        self.layout_probe.last_report = Some(report);
    }

    fn commit_direct_scanout(&mut self) {
        // Read before committing: committing drops the composed form the
        // identity is read from.
        let generation = self.outstanding_direct_generation();
        Self::commit_direct_scanout(self);
        self.record_direct_scanout_episode("flipped", generation, "none");
    }

    fn fall_back_from_direct(&mut self) -> bool {
        // A refusal ends the episode: whatever the driver objected to, the
        // next direct frame is a fresh question and gets a fresh test.
        self.direct_scanout_tested = false;
        let generation = self.outstanding_direct_generation();
        let fell_back = Self::fall_back_from_direct(self);
        if fell_back {
            self.record_direct_scanout_episode("fell_back", generation, "none");
        }
        fell_back
    }

    /// Times the export, and files the result under the path it took.
    ///
    /// This is the whole of what direct scanout skips: a composed frame
    /// waits for the renderer and pays for the draw between the moment its
    /// content was offered and the moment a buffer is ready to submit, while
    /// a direct frame pays only the export path. Which population an export
    /// belongs to is not known until it finishes -- the direct attempt can
    /// fall back and compose inside this same call -- so it is read
    /// afterwards rather than predicted.
    ///
    /// Read from the *export* counter, not the flip counter. A flip happens
    /// later, at submit, so a direct frame's flip has not been counted yet
    /// when its export returns: measuring against it filed every export as
    /// composed and left the direct population empty, which the cost gate
    /// then correctly refused as having nothing to compare.
    fn export_rendered_scanout_buffer(
        &mut self,
        target: LiveGbmEglFrameTargetRecord,
    ) -> LiveRenderedScanoutBufferExport<Self::Owner> {
        let offered = self.frame_offered_at.take();
        let direct_exports_before = self.direct_scanout_exports();
        let export = self.export_rendered_scanout_buffer_measured(target);
        if !matches!(
            export.status,
            LiveRendererScanoutBufferExportStatus::Exported
                | LiveRendererScanoutBufferExportStatus::Pending
        ) {
            self.invalidate_layout_probe();
        }
        if let Some(offered) = offered {
            let direct = self.direct_scanout_exports() > direct_exports_before;
            self.cost.record_offer_to_submit(direct, offered.elapsed());
        }
        export
    }
}
