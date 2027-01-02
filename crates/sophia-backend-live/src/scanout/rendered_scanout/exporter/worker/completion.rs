use super::*;

impl NativeGbmRendererWorker {
    pub fn poll(&mut self) -> WorkerPoll {
        // Busy or idle: a Full-retained combined Release must not wait for idle.
        self.flush_combined_release();
        let Some(mut in_flight) = self.in_flight.take() else {
            self.flush_discarded_release();
            if self.quarantined
                && self.discarded_release.is_none()
                && let Ok(result) = self.result_receiver.try_recv()
            {
                self.release_discarded_result(&result);
            }
            return WorkerPoll::Idle;
        };
        // A stall changes the wait bound, not ownership. Keep validating late
        // replies against the accepted frame so its content can still settle.
        let stalled = self.stalled.take();
        // An accepted combined result is this request's reply (F2); the
        // ordinary channel is never read for it.
        match in_flight
            .ready
            .take()
            .map_or_else(|| self.result_receiver.try_recv(), Ok)
        {
            Ok(result) => {
                self.in_flight = None;
                let age = in_flight.submitted_at.elapsed();
                self.metrics.max_request_age = self.metrics.max_request_age.max(age);
                self.context_status = Some(result.context_status);
                self.persistent_render_stats = result.persistent_render_stats;
                self.gl_identity.merge(&result.gl_identity);
                self.composition_nonzero_rgb_pixels = result.composition_nonzero_rgb_pixels;
                if trace_worker_request(in_flight.request_id) {
                    tracing::debug!(
                        "sophia_renderer_worker schema=2 status=request_received request={} expected={} age_ms={}",
                        result.request_id.0,
                        in_flight.request_id.0,
                        age.as_millis(),
                    );
                }
                // Per-output reply channels make a misdelivered result
                // unreachable rather than merely unlikely, which is why this
                // asks rather than assumes: a result naming another output on
                // this output's own channel means the routing that structure
                // guarantees has been subverted, and the buffer it carries
                // belongs to a slot pool that is not ours to lease from.
                if result.output != self.output {
                    self.metrics.result_misroutes = self.metrics.result_misroutes.saturating_add(1);
                    self.metrics.failures = self.metrics.failures.saturating_add(1);
                    self.quarantined = true;
                    tracing::error!(
                        target: "sophia_scanout_evidence",
                        "sophia_renderer_worker schema=3 status=result_misrouted output={} observed={} request={}",
                        self.output.raw(),
                        result.output.raw(),
                        result.request_id.0,
                    );
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::WorkerDisconnected,
                    );
                }
                if result.request_id != in_flight.request_id
                    || result.correlation != in_flight.correlation
                    || matches!(&result.outcome, WorkerOutcome::Exported { descriptor, capture, .. }
                        if capture.is_some() != in_flight.capture || capture.as_ref().is_some_and(|capture|
                            Some(capture.identity()) != result.correlation.native
                            || i64::from(capture.image().width()) != i64::from(descriptor.size.width)
                            || i64::from(capture.image().height()) != i64::from(descriptor.size.height)))
                    || matches!(&result.outcome, WorkerOutcome::Exported { descriptor, .. }
                        if matches!(in_flight.output_format, Some(sophia_renderer_live::LiveCompositionFormatRequest::Required(format)) if descriptor.format != format))
                    || matches!(&result.outcome, WorkerOutcome::Deferred(frame)
                        if frame_correlation(frame, Some(result.request_id)) != result.correlation)
                {
                    self.metrics.failures = self.metrics.failures.saturating_add(1);
                    self.quarantined = true;
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::WorkerDisconnected,
                    );
                }
                #[cfg(all(
                    feature = "experimental-panel-loan",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                if let Some(current) = &in_flight.panel
                    && matches!(result.outcome, WorkerOutcome::Exported { .. })
                    && (result.correlation.native != self.panel_expected || !current())
                {
                    self.release_discarded_result(&result);
                    return WorkerPoll::Failed(
                        LiveRendererScanoutBufferExportDetail::PanelReadPending,
                    );
                }
                if stalled.is_some() {
                    self.metrics.stall_recoveries = self.metrics.stall_recoveries.saturating_add(1);
                    tracing::info!(
                        target: "sophia_scanout_evidence",
                        "sophia_renderer_worker schema=3 status=stall_recovered output={} request={} age_ms={}",
                        self.output.raw(),
                        in_flight.request_id.0,
                        age.as_millis(),
                    );
                }
                self.head_imports.record(
                    &result.correlation,
                    self.core.image_store,
                    &self.persistent_render_stats,
                );
                match result.outcome {
                    WorkerOutcome::Exported {
                        capture,
                        descriptor,
                        lease_id,
                        slot_token,
                        files,
                    } => {
                        self.metrics.completions = self.metrics.completions.saturating_add(1);
                        #[cfg(feature = "experimental-combined-frame-job")]
                        self.count_combined_completion(in_flight.request_id);
                        WorkerPoll::Exported(NativeGbmRendererWorkerScanoutLease {
                            #[cfg(feature = "experimental-panel-overlay-flip")]
                            panel: None,
                            capture,
                            output: self.output,
                            correlation: result.correlation,
                            descriptor,
                            lease_id,
                            slot_token,
                            files,
                            command_sender: self.core.command_sender.clone(),
                            release_enqueue_failures: Arc::clone(
                                &self.core.release_enqueue_failures,
                            ),
                        })
                    }
                    WorkerOutcome::Failed(detail) => {
                        self.metrics.failures = self.metrics.failures.saturating_add(1);
                        WorkerPoll::Failed(detail)
                    }
                    WorkerOutcome::Deferred(frame) => WorkerPoll::Deferred(frame),
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.in_flight = None;
                self.quarantined = true;
                self.metrics.failures = self.metrics.failures.saturating_add(1);
                WorkerPoll::Failed(LiveRendererScanoutBufferExportDetail::WorkerDisconnected)
            }
            Err(TryRecvError::Empty) => {
                let age = in_flight.submitted_at.elapsed();
                self.metrics.max_request_age = self.metrics.max_request_age.max(age);
                if let Some(stalled) = stalled {
                    let age = stalled.since.elapsed();
                    if age >= LIVE_RENDERER_WORKER_STALL_ABANDON {
                        self.quarantined = true;
                        self.metrics.failures = self.metrics.failures.saturating_add(1);
                        self.metrics.stalls_abandoned =
                            self.metrics.stalls_abandoned.saturating_add(1);
                        WorkerPoll::Failed(LiveRendererScanoutBufferExportDetail::WorkerStalled)
                    } else {
                        self.in_flight = Some(in_flight);
                        self.stalled = Some(stalled);
                        WorkerPoll::Stalled { age }
                    }
                } else if age >= LIVE_RENDERER_WORKER_HARD_STALL {
                    // Not a failure yet: the render is late, not lost. It
                    // is waited for up to the abandon bound with nothing
                    // else submitted (t186).
                    self.in_flight = Some(in_flight);
                    self.stalled = Some(StalledRequest {
                        since: Instant::now(),
                    });
                    self.metrics.hard_stalls = self.metrics.hard_stalls.saturating_add(1);
                    WorkerPoll::HardStalled(age)
                } else {
                    let mut soft_stall_started = false;
                    if age >= LIVE_RENDERER_WORKER_SOFT_STALL && !in_flight.soft_stall_reported {
                        in_flight.soft_stall_reported = true;
                        soft_stall_started = true;
                        self.metrics.soft_stalls = self.metrics.soft_stalls.saturating_add(1);
                    }
                    self.in_flight = Some(in_flight);
                    WorkerPoll::Pending {
                        age,
                        soft_stall_started,
                    }
                }
            }
        }
    }
}
