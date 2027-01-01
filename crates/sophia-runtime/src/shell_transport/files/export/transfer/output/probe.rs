//! A disposable guest can defer consumption of one helper reply. The
//! helper still runs, and its deadline and every custody check still apply.
use super::*;
use crate::{OutputPullProbe, ShellComponentTransport, ShellTransportError};

impl ShellComponentTransport {
    /// Uses the one-based source from OutputBindings. May be armed before
    /// the offer. A hold starts affecting service only after SP1Q.
    pub fn hold_output_pull(&mut self, source: u16, hold: bool) -> Result<(), ShellTransportError> {
        self.wire
            .as_mut()
            .filter(|_| !self.peer_closed)
            .ok_or(ShellTransportError::NotConnected)?
            .export_mut()
            .hold_output_pull(source, hold)
    }

    /// Supply pressure for one eligible waiting offer, before any SP1Q.
    /// The normal cancellation path writes both terminal records.
    pub fn cancel_next_waiting_output(&mut self, source: u16) -> Result<(), ShellTransportError> {
        self.wire
            .as_mut()
            .filter(|_| !self.peer_closed)
            .ok_or(ShellTransportError::NotConnected)?
            .export_mut()
            .cancel_next_waiting_output(source)
    }

    /// No read, poll, acknowledgement or journal consumption.
    pub fn output_pull_probe(&self) -> Option<OutputPullProbe> {
        self.wire.as_ref()?.export().output_pull_probe()
    }
}

fn source_index(source: u16) -> Result<usize, ShellTransportError> {
    match source {
        1 | 2 => Ok(usize::from(source - 1)),
        _ => Err(ShellTransportError::WrongContentRecord),
    }
}

impl ShellFiles {
    pub(in crate::shell_transport) fn cancel_next_waiting_output(
        &mut self,
        source: u16,
    ) -> Result<(), ShellTransportError> {
        let owner = self
            .output_transfer
            .as_mut()
            .ok_or(ShellTransportError::MissingCapability)?;
        let index = source_index(source)?;
        if owner.cancel_waiting.is_some() || owner.sources[index].held.is_some() {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        owner.cancel_waiting = Some(index);
        Ok(())
    }

    pub(in crate::shell_transport) fn hold_output_pull(
        &mut self,
        source: u16,
        hold: bool,
    ) -> Result<(), ShellTransportError> {
        let owner = self
            .output_transfer
            .as_mut()
            .ok_or(ShellTransportError::MissingCapability)?;
        let index = source_index(source)?;
        if hold && owner.probe.held[1 - index] {
            return Err(ShellTransportError::ContentQueueSaturated);
        }
        if owner.probe.held[index] != hold {
            owner.probe.held[index] = hold;
            owner.sources[index].work.notify();
        }
        Ok(())
    }

    pub(in crate::shell_transport) fn output_pull_probe(&self) -> Option<OutputPullProbe> {
        let owner = self.output_transfer.as_ref()?;
        let mut probe = owner.probe.clone();
        if let Some((count, bytes)) = &self.discovery.as_ref()?.first_read {
            probe.first_discovery_count = Some(*count);
            probe.first_discovery = Some(bytes.clone());
        }
        probe.issued = owner.sources.each_ref().map(|source| {
            let held = source.held.as_ref()?;
            matches!(held.phase, Phase::Copying(_)).then_some(held.pending.number)
        });
        Some(probe)
    }
}
