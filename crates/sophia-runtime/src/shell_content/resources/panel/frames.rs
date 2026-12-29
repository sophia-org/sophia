//! Private owner adapter. A complete scene and a byte upload spend one
//! frame credit together. No revision or public frame record is selected
//! here. The owner supplies the validated site and current authority.
use super::*;
use crate::frame_credits::FrameStreamKey;
use crate::shell_content::candidates::{
    FrameAdmissionReservation, FrameCommitState, FrameCopyBinding,
};
use crate::{
    ContentCandidateError as Error, ContentCandidateStore, ContentFrameCommit,
    ContentFrameRequestAdmission as Admission,
};

/// One receiver per stream. Service an admitted transfer through settlement
/// or revoke both stores when the connection ends.
pub struct PanelFrameLane<I> {
    receiver: PanelReceiver<I>,
    key: FrameStreamKey,
    pending: Option<(FrameCopyBinding, u64)>,
}

impl<I: Input> PanelFrameLane<I> {
    pub fn new(receiver: PanelReceiver<I>, key: FrameStreamKey) -> Result<Self, Error> {
        if !key.valid()
            || receiver.pending.is_some()
            || key.grant.connection_epoch != receiver.scope.connection
            || key.grant.content_grant_epoch != receiver.scope.grant
        {
            return Err(Error::Stale);
        }
        Ok(Self {
            receiver,
            key,
            pending: None,
        })
    }

    /// The input stays with the caller on deferral. A refusal consumes
    /// only the input and a refusal record. The request is returned only
    /// after the destination, scene, status and retire intent are reserved.
    pub fn admit(
        &mut self,
        candidates: &mut ContentCandidateStore,
        resources: &mut ContentResourceStore,
        input: &mut Option<(ContentFrameCommit, PanelUpload)>,
        response_room: usize,
        now: Instant,
        now_msec: u64,
    ) -> Result<(Admission, Option<Request>), Error> {
        let (commit, upload) = input.as_ref().ok_or(Error::Stale)?;
        let key = self.key;
        if resources.is_revoked()
            || resources.grant() != key.grant
            || candidates.frame_stream_key(key.output) != Some(key)
            || upload.description.grant != key.grant
            || commit.scene.grant != key.grant
        {
            return Err(Error::Stale);
        }
        if self.pending.is_some() {
            return Ok((Admission::Deferred, None));
        }
        let begin = commit.begin();
        let stale = begin.output != key.output
            || begin.pacing_permit != key.stream_id
            || begin.facts_generation != key.facts_generation
            || commit
                .scene
                .surfaces
                .first()
                .is_some_and(|s| s.allocation != key.allocation);
        let shape = candidates.validate_frame_scene(commit);
        let owner = ContentRetireOwner {
            grant: key.grant,
            output: key.output,
            candidate_generation: begin.candidate_generation,
        };
        let resource = upload.description.resource;
        let job = upload.transfer;
        let mut request = None;
        let decision = candidates.admit_frame_begin_with(
            commit.transaction,
            begin,
            now_msec,
            response_room,
            stale.then_some(Error::Stale),
            || {
                shape?;
                if commit.image.is_some()
                    || !commit
                        .scene
                        .placements
                        .iter()
                        .any(|p| p.resource == resource)
                {
                    return Err(Error::Malformed);
                }
                // Prepared and terminal, request and source release, resource
                // status and eventual resource release.
                if response_room < 6 {
                    return Err(Error::Budget);
                }
                resources.validate_frame_cpu_layers(
                    owner,
                    &commit.scene.placements,
                    Some(resource),
                    commit.retire.map(|r| r.resource),
                )?;
                let retire = if let Some(retire) = commit.retire {
                    let token = ContentRetireToken::default();
                    resources.reserve_retire(owner, retire, &token)?;
                    Some((retire, token))
                } else {
                    None
                };
                request = Some(
                    self.receiver
                        .start(resources, upload.clone(), now, now_msec)
                        .map_err(frame_error)?,
                );
                resources.bind_frame_copy(resource, owner);
                Ok(FrameAdmissionReservation {
                    copy_job: Some(job),
                    commit: Some(FrameCommitState { retire }),
                })
            },
            || {},
        )?;
        if decision != Admission::Deferred {
            let (commit, _) = input.take().expect("peeked frame");
            if decision == Admission::Accepted {
                candidates.install_frame_scene(commit.scene);
                self.pending = Some((candidates.frame_copy_binding(key.output), job));
            }
        }
        Ok((decision, request))
    }

    /// Do at most one receive. Check authority before reading and again
    /// before publication. The ordinary finish_frame_commit still checks
    /// the current scene and allocation before renderer submission.
    pub fn turn(
        &mut self,
        candidates: &mut ContentCandidateStore,
        resources: &mut ContentResourceStore,
        now: Instant,
        now_msec: u64,
        mut active: impl FnMut() -> Option<FrameStreamKey>,
    ) -> Result<Step, Error> {
        let (binding, job) = self.pending.ok_or(Error::Stale)?;
        if resources.grant() != binding.key.grant {
            return Err(Error::Stale);
        }
        let (resource, transfer) = self.receiver.reservation(resources).map_err(frame_error)?;
        let cancellation = transfer.stopped;
        candidates.expire(now_msec)?;
        let stopped = candidates.frame_copy_stop(&binding, job)?;
        let scope = self.receiver.scope;
        let result = if let Some((reason, _)) = cancellation {
            Err(if reason == ContentReason::Cancelled {
                Error::Cancelled
            } else {
                Error::Stale
            })
        } else if let Some(error) = stopped {
            Err(error)
        } else if active() != Some(binding.key) {
            Err(Error::AllocationLost)
        } else {
            match self.receiver.read(resources, scope, now) {
                Ok(Step::Complete) if active() != Some(binding.key) => Err(Error::AllocationLost),
                Ok(Step::Complete) => self.receiver.publish(resources, scope).map_err(frame_error),
                Ok(step) => return Ok(step),
                Err(error) => Err(frame_error(error)),
            }
        };
        // The receiver settles its own I/O failures. A stop from the
        // candidate or allocation owner must close the ambiguous stream.
        if let Err(error) = result
            && self.receiver.pending.take().is_some()
        {
            self.receiver.input.close();
            let reason = if error == Error::Timeout {
                ContentReason::Timeout
            } else {
                ContentReason::Revoked
            };
            if let Some((cause, transaction)) = cancellation {
                resources.abort_finished(resource, cause, Some(transaction));
            } else {
                resources.abort_finished(resource, reason, None);
            }
        }
        candidates.finish_frame_copy(&binding, job, result.err(), now_msec)?;
        self.pending = None;
        result
    }
}

fn frame_error(failure: Failure) -> Error {
    match failure {
        Failure::Stale | Failure::Closed => Error::Stale,
        Failure::Budget | Failure::Busy => Error::Budget,
        Failure::Deadline => Error::Timeout,
        Failure::Link | Failure::Interrupted | Failure::Incomplete => Error::Incomplete,
        _ => Error::Malformed,
    }
}
