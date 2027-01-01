use super::super::combined;
use super::*;

/// Serves every output's parked or newly forwarded frame, before the next
/// command, so a slot freed by the last command goes to the parked frame
/// first. `None` when no output has a combined route: then only the command
/// channel can need the worker. Otherwise the earliest parked deadline, which
/// bounds the wait.
pub(super) fn serve_combined<D>(
    outputs: &mut BTreeMap<LiveRendererWorkerOutputKey, WorkerOutputState>,
    context: &mut Option<NativeGbmRenderedScanoutContext<D>>,
    next_lease_id: &mut u64,
    context_status: NativeGbmRenderedScanoutContextStatus,
    observation_order: u64,
    #[cfg(all(
        any(test, feature = "test-support"),
        feature = "experimental-combined-frame-job"
    ))]
    hooks: &mut seam::Hooks,
) -> Option<Option<Instant>>
where
    D: AsFd,
{
    let now = Instant::now();
    let mut routed = false;
    let mut earliest: Option<Instant> = None;
    for (&output, state) in outputs.iter_mut() {
        let Some(mut route) = state.combined.take() else {
            continue;
        };
        routed = true;
        #[cfg(all(
            any(test, feature = "test-support"),
            feature = "experimental-combined-frame-job"
        ))]
        let Some(now) = seam::gate::hold(&mut hooks.gate, output, &mut route, now) else {
            state.combined = Some(route);
            continue;
        };
        route.serve(now, |plan, pixels, description| {
            let correlation = plan.correlation();
            combined::attempt(
                &mut *state,
                plan,
                pixels,
                description,
                |state, input, request| {
                    let frame_kind = match &input {
                        combined::RenderInput::Bound(frame, _) => {
                            Some(pending_frame_kind_name(frame.frame()))
                        }
                        // Nothing was drawn, so nothing was attempted.
                        combined::RenderInput::Failed(_) => None,
                    };
                    let _ = sophia_renderer_live::take_live_scanout_attempts();
                    let outcome = match (input, context.as_mut()) {
                        (combined::RenderInput::Failed(detail), _) => WorkerOutcome::Failed(detail),
                        #[cfg(all(
                            any(test, feature = "test-support"),
                            feature = "experimental-combined-frame-job"
                        ))]
                        (combined::RenderInput::Bound(frame, slot_token), _)
                            if hooks.seam.is_some() =>
                        {
                            seam::render_deterministic(
                                &mut hooks.seam,
                                state,
                                next_lease_id,
                                frame.into_frame(),
                                request.target,
                                request.output_format,
                                slot_token,
                            )
                        }
                        (combined::RenderInput::Bound(frame, slot_token), Some(context)) => {
                            render_frame_in_slot(
                                context,
                                output,
                                request.target,
                                frame.into_frame(),
                                sophia_renderer_live::LiveCompositionOutputRequest {
                                    preferred_modifiers: &request.preferred_modifiers,
                                    format: request.output_format,
                                },
                                next_lease_id,
                                slot_token,
                                state,
                                None,
                            )
                        }
                        (combined::RenderInput::Bound(..), None) => WorkerOutcome::Failed(
                            LiveRendererScanoutBufferExportDetail::BackendDeviceUnavailable,
                        ),
                    };
                    if let Some(frame_kind) = frame_kind {
                        state.report_attempts(
                            &outcome,
                            output,
                            combined::COMBINED_REQUEST,
                            frame_kind,
                        );
                    }
                    worker_result(
                        context.as_ref(),
                        output,
                        combined::COMBINED_REQUEST,
                        correlation,
                        context_status,
                        observation_order,
                        outcome,
                    )
                },
            )
        });
        if let Some(deadline) = route.deadline() {
            earliest = Some(earliest.map_or(deadline, |current| current.min(deadline)));
        }
        state.combined = Some(route);
    }
    routed.then_some(earliest)
}

impl combined::CombinedSlots for WorkerOutputState {
    fn try_acquire(&mut self) -> LiveRendererFrameSlotAcquire {
        self.frame_slots.try_acquire()
    }

    fn release_unused(&mut self, token: LiveRendererFrameSlotToken) {
        let _ = self.frame_slots.release(token);
    }

    fn release_failed(&mut self, token: LiveRendererFrameSlotToken) {
        // As render_frame: a failed render may have written part of its damage.
        self.slot_damage.invalidate(token.slot_id());
        let _ = self.frame_slots.release(token);
    }
}
