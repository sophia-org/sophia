//! Revision 22 retains the SFT wire layout. The field interpreted as output
//! facts by older hosts instead selects the exact binding on this connection.
use super::{ShellComponentTransport, ShellTransportError as Error};
use crate::frame_credits::FrameStreamKey;
use crate::{
    ContentCandidateContext, ContentEpochRegistry, ContentFrameAdmission,
    ContentFrameRequestAdmission as Admission,
};
use sophia_protocol::shell_files::ShellFrameRecord;

impl ShellComponentTransport {
    fn output_routes<'a>(
        &'a self,
        epochs: &'a mut ContentEpochRegistry,
    ) -> Result<crate::OutputFrameRoutes<'a>, Error> {
        let bindings = self
            .wire
            .as_ref()
            .and_then(|w| w.export().output_owner())
            .ok_or(Error::NotConnected)?;
        epochs
            .output_frame_routes(bindings)
            .ok_or(Error::WrongContentGrant)
    }

    pub(super) fn reconcile_output_frames(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        now: u64,
    ) -> Result<(), Error> {
        self.output_routes(epochs)?.reconcile(now)?;
        self.flush_content_frame_events(epochs, now)
    }

    pub(super) fn accept_output_frames(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        maximum: usize,
        now: u64,
    ) -> Result<usize, Error> {
        self.reconcile_output_frames(epochs, now)?;
        let mut processed = 0;
        while processed < maximum {
            // A ready commit already owns its terminal credit. Give it the
            // next service slot even under continuous controls on a sibling.
            if epochs
                .active_candidates(self.store_grant)
                .ok_or(Error::WrongContentGrant)?
                .ready_frame_commit()
                .is_some()
            {
                break;
            }
            let Some(record) = self
                .wire
                .as_ref()
                .ok_or(Error::NotConnected)?
                .export()
                .peek_frame_request()
            else {
                break;
            };
            let room = (0..=4)
                .rev()
                .find(|n| self.control_capacity_available(epochs, *n))
                .unwrap_or(0);
            let decision = match record {
                ShellFrameRecord::Open { transaction, key }
                | ShellFrameRecord::Close { transaction, key } => {
                    let route = FrameStreamKey {
                        grant: key.grant,
                        output: key.output,
                        allocation: key.allocation,
                        facts_generation: key.facts_generation,
                        stream_id: key.stream_id,
                    };
                    // The input and route table share one owner. Mark custody
                    // first and take exactly this input once its credit exists.
                    let mut take = false;
                    let mut routes = self.output_routes(epochs)?;
                    let answer = if matches!(record, ShellFrameRecord::Open { .. }) {
                        routes.open(*transaction, route, now, room, || take = true)?
                    } else {
                        routes.close(*transaction, route, now, room, || take = true)?
                    };
                    if take {
                        self.files_mut()
                            .ok_or(Error::NotConnected)?
                            .export_mut()
                            .take_frame_request()
                            .ok_or(Error::WrongContentRecord)?;
                    }
                    answer
                }
                ShellFrameRecord::Commit(_) => {
                    let files = self.files_mut().ok_or(Error::NotConnected)?.export_mut();
                    let consumed = files.admit_output_commit(epochs, now, room)?;
                    match consumed {
                        Some(ContentFrameAdmission::Deferred) | None => Admission::Deferred,
                        Some(ContentFrameAdmission::Refused(reason)) => Admission::Refused(reason),
                        Some(ContentFrameAdmission::Accepted { .. }) => Admission::Accepted,
                    }
                }
                _ => return Err(Error::WrongContentRecord),
            };
            if decision == Admission::Deferred {
                break;
            }
            processed += 1;
            self.flush_content_frame_events(epochs, now)?;
        }
        Ok(processed)
    }

    pub(super) fn finish_output_frames(
        &mut self,
        epochs: &mut ContentEpochRegistry,
        contexts: &[ContentCandidateContext<'_>],
        mut processed: usize,
        maximum: usize,
        now: u64,
    ) -> Result<usize, Error> {
        while processed < maximum && self.control_capacity_available(epochs, 0) {
            let store = epochs
                .active_candidates(self.store_grant)
                .ok_or(Error::WrongContentGrant)?;
            let Some((output, generation)) = store.ready_frame_commit() else {
                break;
            };
            let before = store.pending_event_count();
            let interaction = contexts
                .iter()
                .find(|c| c.output == output)
                .ok_or(Error::WrongContentGrant)?
                .interaction_generation;
            let result = self
                .output_routes(epochs)?
                .finish(output, generation, interaction, now);
            let reported = epochs
                .active_candidates(self.store_grant)
                .is_some_and(|store| store.pending_event_count() > before);
            self.flush_content_frame_events(epochs, now)?;
            if !reported {
                result?;
            }
            processed += 1;
        }
        Ok(processed)
    }
}
