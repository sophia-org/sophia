//! Owner admission reserves the complete control response before taking input.
use super::{ShellComponentTransport, ShellTransportError};
use crate::frame_credits::FrameStreamKey;
use crate::{ContentCandidateContext, ContentEpochRegistry, ContentFrameRequestAdmission};
use sophia_protocol::shell_files::{SHELL_FRAME_CAPABILITY, ShellFrameRecord};

impl ShellComponentTransport {
    /// Admit the oldest SFT controls against fresh owner-supplied output contexts.
    /// A complete frame stays ahead of later controls until its own owner takes it.
    /// Missing output context produces a reserved Stale refusal, never an invented grant.
    ///
    /// # Errors
    /// Invalid connection/custody, grant or clock fails without consuming that input.
    pub fn service_content_frame_controls(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        contexts: &[ContentCandidateContext<'_>],
        now_msec: u64,
    ) -> Result<usize, ShellTransportError> {
        if self.capabilities & SHELL_FRAME_CAPABILITY == 0 {
            return Err(ShellTransportError::MissingCapability);
        }
        let limits = self
            .content_limits
            .as_ref()
            .ok_or(ShellTransportError::MissingCapability)?;
        let maximum = limits.max_frames_per_service_tick as usize;
        let grant = self.store_grant;
        if self.content_grant != Some(grant) {
            return Err(ShellTransportError::WrongContentGrant);
        }
        self.poll_io(epochs)?;
        #[cfg(feature = "experimental-panel-transfer")]
        let retained = self
            .files_mut()
            .is_some_and(|f| f.export().retained_frames());
        epochs
            .active_candidates_mut(grant)
            .ok_or(ShellTransportError::MissingCapability)?
            .expire(now_msec)?;
        self.flush_content_frame_events(epochs, now_msec)?;
        #[cfg(feature = "experimental-output-bindings")]
        if super::negotiation_panel::output_bar(self.capabilities) {
            return self.accept_output_frames(epochs, maximum, now_msec);
        }
        let mut processed = 0;
        while processed < maximum {
            let request = self
                .files_mut()
                .ok_or(ShellTransportError::NotConnected)?
                .export()
                .peek_frame_request();
            let Some(request) = request else {
                break;
            };
            let (transaction, key, open) = match request {
                ShellFrameRecord::Open { transaction, key } => (*transaction, *key, true),
                ShellFrameRecord::Close { transaction, key } => (*transaction, *key, false),
                #[cfg(feature = "experimental-panel-transfer")]
                ShellFrameRecord::Commit(_) if retained => {
                    if !self.admit_retained_commit(epochs, contexts, now_msec)? {
                        break;
                    }
                    processed += 1;
                    self.flush_content_frame_events(epochs, now_msec)?;
                    continue;
                }
                ShellFrameRecord::Commit(_) => break,
                _ => return Err(ShellTransportError::WrongContentRecord),
            };
            let expected = if open {
                ShellFrameRecord::Open { transaction, key }
            } else {
                ShellFrameRecord::Close { transaction, key }
            };
            let key = FrameStreamKey {
                grant: key.grant,
                output: key.output,
                allocation: key.allocation,
                facts_generation: key.facts_generation,
                stream_id: key.stream_id,
            };
            let room = (0..=2)
                .rev()
                .find(|room| self.control_capacity_available(epochs, *room))
                .unwrap_or(0);
            let files = self.files_mut().ok_or(ShellTransportError::NotConnected)?;
            let candidates = epochs
                .active_candidates_mut(grant)
                .ok_or(ShellTransportError::MissingCapability)?;
            let consume = || {
                assert_eq!(
                    files.export_mut().take_frame_request(),
                    Some(expected),
                    "take exactly the reserved SFT control"
                )
            };
            let decision = if open {
                let context = contexts
                    .iter()
                    .find(|context| context.output == key.output)
                    .copied();
                candidates.admit_frame_open(transaction, key, context, now_msec, room, consume)?
            } else {
                candidates.admit_frame_close(transaction, key, now_msec, room, consume)?
            };
            if decision == ContentFrameRequestAdmission::Deferred {
                break;
            }
            processed += 1;
            self.flush_content_frame_events(epochs, now_msec)?;
        }
        Ok(processed)
    }

    /// No upload accompanies this commit. Use the ordinary frame ledger and
    /// keep the input queued if it cannot reserve the complete response.
    #[cfg(feature = "experimental-panel-transfer")]
    fn admit_retained_commit(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        contexts: &[ContentCandidateContext<'_>],
        now: u64,
    ) -> Result<bool, ShellTransportError> {
        use crate::{ContentFrameAdmission, ContentFrameRequestAdmission as Admission};
        let grant = self.store_grant;
        epochs
            .active_candidates_mut(grant)
            .ok_or(ShellTransportError::WrongContentGrant)?
            .reconcile_frame_streams(contexts, now)?;
        let room = (0..=4)
            .rev()
            .find(|n| self.control_capacity_available(epochs, *n))
            .unwrap_or(0);
        let files = self
            .files_mut()
            .ok_or(ShellTransportError::NotConnected)?
            .export_mut();
        if !files.retained_target_matches(grant) {
            return Err(ShellTransportError::WrongContentGrant);
        }
        let decision = files.with_frame_commit(|input| {
            let (decision, job) = epochs.reserve_frame_commit::<()>(
                None,
                None,
                input,
                room,
                false,
                None,
                now,
                #[cfg(any(test, feature = "experimental-combined-frame-job"))]
                None,
            )?;
            debug_assert!(job.is_none());
            Ok(match decision {
                Admission::Deferred => ContentFrameAdmission::Deferred,
                Admission::Refused(reason) => ContentFrameAdmission::Refused(reason),
                Admission::Accepted => ContentFrameAdmission::Accepted { copy_job: None },
            })
        })?;
        Ok(!matches!(
            decision,
            None | Some(ContentFrameAdmission::Deferred)
        ))
    }

    pub(super) fn service_ready_frame_commits(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        contexts: &[ContentCandidateContext<'_>],
        now_msec: u64,
    ) -> Result<usize, ShellTransportError> {
        let mut processed = self.service_content_frame_controls(epochs, contexts, now_msec)?;
        let maximum = self
            .content_limits
            .as_ref()
            .expect("control service checked limits")
            .max_frames_per_service_tick as usize;
        #[cfg(feature = "experimental-output-bindings")]
        if super::negotiation_panel::output_bar(self.capabilities) {
            return self.finish_output_frames(epochs, contexts, processed, maximum, now_msec);
        }
        epochs
            .active_candidates_mut(self.store_grant)
            .ok_or(ShellTransportError::MissingCapability)?
            .reconcile_frame_streams(contexts, now_msec)?;
        self.flush_content_frame_events(epochs, now_msec)?;
        while processed < maximum && self.control_capacity_available(epochs, 0) {
            let (resources, candidates) = epochs
                .active_pair_mut(self.store_grant)
                .ok_or(ShellTransportError::MissingCapability)?;
            let Some((output, generation)) = candidates.ready_frame_commit() else {
                break;
            };
            let before = candidates.pending_event_count();
            let result = candidates.finish_frame_commit(
                output,
                generation,
                contexts
                    .iter()
                    .find(|context| context.output == output)
                    .copied(),
                resources,
                now_msec,
            );
            let reported = candidates.pending_event_count() > before;
            self.flush_content_frame_events(epochs, now_msec)?;
            if let Err(error) = result
                && !reported
            {
                return Err(error.into());
            }
            processed += 1;
        }
        Ok(processed)
    }
}
