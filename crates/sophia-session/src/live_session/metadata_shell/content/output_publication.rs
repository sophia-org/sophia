//! Publish a bar's output facts and its source bindings before serving requests.
use super::*;
#[cfg(feature = "experimental-output-bindings")]
use sophia_protocol::TransactionId;
#[cfg(feature = "experimental-output-bindings")]
use sophia_runtime::OutputBindingRow;

#[cfg(feature = "experimental-output-bindings")]
type ServiceResult<T> = Result<T, Box<dyn std::error::Error>>;

impl LiveContentSession {
    /// On a full journal, stop this pass. Retry the pair or the remaining
    /// retirement work before resolving any allocation on the changed heads.
    #[cfg(feature = "experimental-output-bindings")]
    pub(in crate::live_session::metadata_shell) fn service_output_bindings(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        outputs: &[HeadlessOutput],
        #[cfg(feature = "experimental-target-pointer")]
        pointer: &mut actions::pointer::PointerState,
        transaction: &mut dyn FnMut() -> ServiceResult<TransactionId>,
    ) -> ServiceResult<bool> {
        self.stage = ContentServiceStage::Outputs;
        let grant = transport
            .content_grant()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        let view = geometry::project(grant, self.facts_generation, &self.published_facts, outputs)?;
        // An unpublished proposal can be rolled back. Recompute this gate each
        // pass, retaining the presented rows until retirement actually commits.
        self.revoking_outputs.clear();
        // A rollback after a full journal still owes Runtime a visit. With
        // the old rows restored the reducer clears the debt without a write.
        if self.publication_owed
            || view.facts.facts_generation != self.facts_generation
            || view.unsupported != self.unsupported_scales
        {
            if let Some(old) = transport.content_output_bindings() {
                for row in &old.rows {
                    if let OutputBindingRow::Bound(key) = row
                        && view
                            .interruption(&self.published_facts, key.output)
                            .is_some()
                    {
                        self.revoking_outputs.push(key.output);
                        self.actions.revoke_output(key.output);
                    }
                }
            }
            for index in 0..self.revoking_outputs.len() {
                let output = self.revoking_outputs[index];
                #[cfg(feature = "experimental-target-pointer")]
                self.interrupt_output_pointer(
                    pointer,
                    transport,
                    Some(output),
                    view.interruption(&self.published_facts, output)
                        .expect("changed output"),
                    transaction,
                )?;
                if !self.actions.cancel_output(output, transport, transaction)? {
                    return Ok(false);
                }
            }
            match transport.publish_content_output_bindings(transaction()?, &view.facts, |row| {
                view.eligibility(row)
            }) {
                Ok(()) => self.publication_owed = false,
                Err(ShellTransportError::ContentQueueSaturated) => {
                    self.publication_owed = true;
                    return Ok(false);
                }
                Err(error) => return Err(error.into()),
            }
            self.facts_generation = view.facts.facts_generation;
            self.published_facts = view.facts.outputs;
            self.unsupported_scales = view.unsupported;
        }
        let snapshot = transport
            .content_output_bindings()
            .filter(|s| s.grant == grant && s.facts_generation == self.facts_generation)
            .ok_or(ShellTransportError::WrongContentGrant)?;
        self.retain_bound_work_areas(&snapshot.rows);
        // Always revisit a committed retirement, including after a full journal
        // or a held reader. A new publication is not required to make progress.
        let mut retiring = Vec::new();
        for row in &snapshot.rows {
            if let OutputBindingRow::Retiring(key) = row {
                runtime.begin_output_bar_retirement(key.grant, key.output);
                self.presented.remove(&key.output);
                self.actions.retire_dismissals(key.output);
                retiring.push(*key);
            }
        }
        self.revoking_outputs.clear();
        for key in retiring {
            if let Some(index) = self.pending.iter().position(|p| {
                p.output == key.output
                    && p.grant == key.grant
                    && p.binding_generation == key.binding_generation
            }) {
                let pending = &self.pending[index];
                match transport.content_submission_cancelled_at(
                    key.grant,
                    key.output,
                    pending.candidate_generation,
                    self.now_msec(),
                ) {
                    Ok(()) => {
                        self.pending.remove(index);
                    }
                    Err(ShellTransportError::ContentQueueSaturated) => return Ok(false),
                    Err(error) => return Err(error.into()),
                }
            }
            runtime.retire_shell_bar(key.grant, key.output);
            match transport.settle_content_output_binding(transaction()?, key, self.now_msec()) {
                // A copy or a reader on this output does not stop another bar.
                Ok(_) => {}
                Err(ShellTransportError::ContentQueueSaturated) => return Ok(false),
                Err(error) => return Err(error.into()),
            }
        }
        // Successful settlement may already have assigned a new generation
        // to a resized output. Register the actual owners before admission.
        let current = transport
            .content_output_bindings()
            .ok_or(ShellTransportError::WrongContentGrant)?;
        for row in &current.rows {
            if let OutputBindingRow::Bound(key) = row {
                let descriptor = outputs
                    .iter()
                    .find(|o| o.id.raw() == key.output.id)
                    .ok_or("bound bar has no current output")?;
                runtime.register_output_bar(key.grant, key.output, *descriptor)?;
            }
        }
        Ok(true)
    }

    /// A one-row bar has no binding to publish. Its picture is registered, so
    /// that a rebuild for another output leaves its input as it was.
    #[cfg(feature = "experimental-output-bindings")]
    pub(in crate::live_session::metadata_shell) fn register_selected_bar(
        &self,
        grant: sophia_protocol::ContentGrant,
        runtime: &mut sophia_backend_live::LiveProductionVisualRuntime,
        selected: HeadlessOutput,
    ) -> Result<(), &'static str> {
        for row in &self.published_facts {
            if self.presented.contains_key(&row.output)
                || self.pending.iter().any(|p| p.output == row.output)
            {
                runtime.register_output_bar(grant, row.output, selected)?;
            }
        }
        Ok(())
    }

    pub(super) fn stream_generation(
        &self,
        transport: &ShellTransportConnection<'_>,
        output: ContentOutputId,
    ) -> Option<u64> {
        #[cfg(feature = "experimental-output-bindings")]
        if self.each_output {
            return transport
                .content_output_bindings()?
                .rows
                .iter()
                .find_map(|row| match row {
                    OutputBindingRow::Bound(key) if key.output == output => {
                        Some(key.binding_generation)
                    }
                    _ => None,
                });
        }
        #[cfg(not(feature = "experimental-output-bindings"))]
        let _ = (transport, output);
        Some(self.facts_generation)
    }
}
