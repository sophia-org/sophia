//! Commit the projection, its routes, both encoded objects and both receipts
//! together. The second publication is sufficient on a binding-only change.
use super::*;

#[cfg(all(
    feature = "test-support",
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "../../../../tests/support/session_output_bar.rs"]
mod session_fixture;
#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
#[path = "../../../../tests/support/shell_output_feeds.rs"]
mod tests;
use crate::{ContentAllocationStore, OutputBindingRow, OutputBindingsSnapshot};
use sophia_protocol::{ContentOutputFacts, shell_r22 as wire};

fn row(value: OutputBindingRow) -> wire::OutputBinding {
    use crate::UnboundReason as Reason;
    use wire::{BindingState as State, UnboundReason as Why};
    let state = match value {
        OutputBindingRow::Bound(key) => State::Bound {
            source: key.source.into(),
            generation: key.binding_generation,
        },
        OutputBindingRow::Retiring(key) => State::Retiring {
            source: key.source.into(),
            generation: key.binding_generation,
        },
        OutputBindingRow::Unbound(_, why) => State::Unbound(match why {
            Reason::UnsupportedScale => Why::UnsupportedScale,
            Reason::AllBound => Why::NoSource,
            Reason::Excluded => Why::LeftOut,
            Reason::Settling => Why::SourceSettling,
            Reason::GenerationExhausted => Why::GenerationsExhausted,
        }),
    };
    wire::OutputBinding {
        output: value.output(),
        state,
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn output_owner(&self) -> Option<&crate::OutputBindings> {
        self.bindings.as_ref()
    }

    fn publish_projection(
        &mut self,
        transaction: TransactionId,
        changed: Option<&ContentOutputFacts>,
        next: &OutputBindingsSnapshot,
    ) -> Result<(), Errno> {
        if self.revoked || !self.negotiated || self.epoch != next.grant.connection_epoch {
            return Err(Errno::ESTALE);
        }
        let count = 1 + usize::from(changed.is_some());
        if !self.journal.publications_fit(count) {
            return Err(Errno::EAGAIN);
        }
        let after = self
            .next_qid
            .checked_add(count as u64)
            .ok_or(Errno::ENOSPC)?;
        let mut events = Vec::with_capacity(count);
        let mut stage = |kind, bytes: Vec<u8>| {
            let qid = self.next_qid + events.len() as u64;
            events.push(ShellFileObjectPublished {
                object: kind,
                generation: next.facts_generation,
                qid,
            });
            Arc::new(Object { kind, qid, bytes })
        };
        let outputs = if let Some(facts) = changed {
            let header = ShellFileHeader {
                kind: ShellFileKind::Outputs,
                connection_epoch: self.epoch,
                submission_id: 0,
                sequence: 0,
            };
            let record = ShellFileTransactionRecord {
                transaction,
                record: ShellContentRecord::OutputFacts(facts.clone()),
            };
            let bytes = encode_shell_file_outputs(header, &record).map_err(|_| Errno::EINVAL)?;
            Some(stage(header.kind, bytes))
        } else {
            None
        };
        let bytes = wire::OutputBindings {
            transaction,
            grant: next.grant,
            facts_generation: next.facts_generation,
            bindings_revision: next.bindings_revision,
            rows: next.rows.iter().copied().map(row).collect(),
        }
        .encode(2)
        .map_err(|_| Errno::EINVAL)?;
        let bindings = stage(ShellFileKind::OutputBindings, bytes);
        self.journal.publish_outputs(&events)?;
        self.next_qid = after;
        if let Some(outputs) = outputs {
            self.outputs.current = Some(outputs);
        }
        self.output_bindings.current = Some(bindings);
        Ok(())
    }

    pub(in crate::shell_transport) fn update_bindings(
        &mut self,
        store: &mut ContentAllocationStore,
        transaction: TransactionId,
        facts: &ContentOutputFacts,
        change: impl FnOnce(
            &mut crate::OutputBindings,
            &mut dyn FnMut(&OutputBindingsSnapshot) -> bool,
        ) -> Result<(), crate::OutputBindingError>,
    ) -> Result<(), crate::shell_transport::ShellTransportError> {
        use crate::shell_transport::ShellTransportError as Error;
        let mut owner = self.bindings.take().ok_or(Error::MissingCapability)?;
        let changed = owner
            .snapshot()
            .is_none_or(|p| p.facts_generation != facts.facts_generation);
        let mut publication = Ok(());
        let result = change(&mut owner, &mut |next| {
            let install = store.install_output_facts(facts, next, || {
                publication = self
                    .publish_projection(transaction, changed.then_some(facts), next)
                    .map_err(|e| match e {
                        Errno::EAGAIN => Error::ContentQueueSaturated,
                        _ => Error::Io(format!("binding publication: {e:?}")),
                    });
                publication.is_ok()
            });
            if publication.is_ok() {
                publication = install.map_err(Error::ContentAllocation);
            }
            publication.is_ok()
        });
        self.bindings = Some(owner);
        publication?;
        result.map_err(|_| Error::WrongContentRecord)
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn output_request(
        &self,
    ) -> Option<(usize, &wire::allocation::BoundRecord)> {
        self.inbound
            .iter()
            .enumerate()
            .find_map(|(at, item)| match item {
                Inbound::BoundAllocation(value) => Some((at, value.as_ref())),
                _ => None,
            })
    }

    pub(in crate::shell_transport) fn accept_output_request(&mut self, at: usize) {
        let item = self.inbound.remove(at);
        debug_assert!(matches!(item, Some(Inbound::BoundAllocation(_))));
    }

    /// A result already reserved its control credit. Change discovery just
    /// before handing that same result to the connection's FIFO.
    pub(in crate::shell_transport) fn publish_discovery_change(
        &mut self,
        store: &ContentAllocationStore,
        result: &sophia_protocol::ContentAllocationResult,
        generation: u64,
    ) -> Result<(), Errno> {
        if result.status == 2 {
            return Ok(());
        }
        let owner = self.bindings.as_ref().ok_or(Errno::ESTALE)?;
        let key = owner
            .snapshot()
            .ok_or(Errno::ESTALE)?
            .rows
            .iter()
            .find_map(|row| match row {
                OutputBindingRow::Bound(k) | OutputBindingRow::Retiring(k)
                    if k.output == result.output && k.binding_generation == generation =>
                {
                    Some(*k)
                }
                _ => None,
            })
            .ok_or(Errno::ESTALE)?;
        let discovery = self.discovery.as_mut().ok_or(Errno::ESTALE)?;
        match result.status {
            1 => {
                let snapshot = store
                    .snapshots()
                    .into_iter()
                    .find(|s| s.allocation == result.allocation)
                    .ok_or(Errno::ESTALE)?;
                discovery.upsert(owner, key, &snapshot)
            }
            4 if owner.current(key)
                && result.parent != Default::default()
                && result.reason == sophia_protocol::ContentReason::AllocationLost as u16 =>
            {
                discovery.dismiss(key, result.allocation)
            }
            3 | 4 => discovery.remove(key, result.allocation),
            _ => Err(Errno::EINVAL),
        }
    }
}

impl ShellFiles {
    pub(super) fn decode_output_frame_record(
        &self,
        kind: ShellFileKind,
        bytes: &[u8],
    ) -> Result<Inbound, Errno> {
        if !self.retained_frames() {
            return Err(Errno::EACCES);
        }
        if kind == ShellFileKind::FrameCommit {
            let limits = self.content_limits.as_ref().ok_or(Errno::EACCES)?;
            let limits = crate::panel_r20::r20_limits(limits, self.pointer_permissions);
            let mut frame =
                wire::frame::decode_commit(&limits, bytes).map_err(|_| Errno::EINVAL)?;
            if frame.commit.image.is_some() {
                return Err(Errno::EACCES);
            }
            frame.commit.candidate.facts_generation = frame.binding_generation;
            let flags;
            (frame.commit.candidate.targets, flags) = frame.targets.into_iter().unzip();
            return Ok(Inbound::FlaggedCommit(
                Box::new(ShellFrameRecord::Commit(frame.commit)),
                flags,
            ));
        }
        let mut frame =
            wire::frame::decode(bytes, ShellFileClass::Candidate).map_err(|_| Errno::EINVAL)?;
        match &mut frame.record {
            ShellFrameRecord::Open { key, .. } | ShellFrameRecord::Close { key, .. } => {
                key.facts_generation = frame.binding_generation;
            }
            _ => return Err(Errno::EINVAL),
        }
        Ok(Inbound::Frame(Box::new(frame.record)))
    }

    pub(in crate::shell_transport) fn admit_output_commit(
        &mut self,
        epochs: &mut crate::ContentEpochRegistry,
        now: u64,
        room: usize,
    ) -> Result<Option<crate::ContentFrameAdmission>, crate::ContentCandidateError> {
        use crate::{ContentFrameAdmission, ContentFrameRequestAdmission as Decision};
        let bindings = self
            .bindings
            .take()
            .ok_or(crate::ContentCandidateError::Stale)?;
        let result = self.with_frame_commit(|input| {
            let mut routes = epochs
                .output_frame_routes(&bindings)
                .ok_or(crate::ContentCandidateError::Stale)?;
            Ok(match routes.commit(input, now, room)? {
                Decision::Accepted => ContentFrameAdmission::Accepted { copy_job: None },
                Decision::Refused(reason) => ContentFrameAdmission::Refused(reason),
                Decision::Deferred => ContentFrameAdmission::Deferred,
            })
        });
        self.bindings = Some(bindings);
        result
    }
}
