//! Publish a bar's output facts and its source bindings before serving requests.
use super::*;
use sophia_protocol::TransactionId;
#[cfg(feature = "experimental-output-bindings")]
use sophia_runtime::OutputBindingRow;

type ServiceResult<T> = Result<T, Box<dyn std::error::Error>>;

impl LiveContentSession {
    /// False leaves both publications pending. Wait for the next service pass
    /// before resolving any allocation or candidate against the changed heads.
    pub(super) fn publish_service_outputs(
        &mut self,
        transport: &mut ShellTransportConnection<'_>,
        outputs: &[HeadlessOutput],
        transaction: &mut dyn FnMut() -> ServiceResult<TransactionId>,
    ) -> ServiceResult<bool> {
        #[cfg(feature = "experimental-output-bindings")]
        if self.each_output {
            let grant = transport
                .content_grant()
                .ok_or(ShellTransportError::WrongContentGrant)?;
            let view =
                geometry::project(grant, self.facts_generation, &self.published_facts, outputs)?;
            if view.facts.facts_generation != self.facts_generation
                || view.unsupported != self.unsupported_scales
            {
                match transport.publish_content_output_bindings(
                    transaction()?,
                    &view.facts,
                    |row| view.eligibility(row),
                ) {
                    Ok(()) => {}
                    Err(ShellTransportError::ContentQueueSaturated) => return Ok(false),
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
            return Ok(true);
        }
        self.publish_outputs(transport, outputs, transaction)?;
        Ok(true)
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
