//! Prepared before launch. Only the exact reservation can consume the listener.
use super::*;

#[derive(Default, PartialEq)]
pub(super) enum Sheet {
    #[default]
    Ordinary,
    Prepared,
    Selected(ContentGrant),
}

impl ShellComponentConnections {
    /// Timing only. A reserved or negotiating connection cannot serve pixels.
    pub(crate) fn sheet_selected(&self, key: ComponentConnectionKey) -> bool {
        self.connections
            .get(key.slot)
            .is_some_and(|c| c.sheet == Sheet::Selected(key.grant))
    }

    pub(crate) fn connected_sheet(
        &self,
        key: ComponentConnectionKey,
    ) -> Result<bool, ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Connected)?;
        match self.connections[key.slot].sheet {
            Sheet::Ordinary => Ok(false),
            Sheet::Selected(grant) if grant == key.grant => Ok(true),
            _ => Err(ComponentConnectionError::StaleAttempt),
        }
    }
}

#[cfg_attr(
    not(test),
    allow(dead_code, reason = "private process selector follows separately")
)]
impl ShellComponentConnections {
    pub(crate) fn prepare_sheet_listener(
        &mut self,
        slot: usize,
    ) -> Result<(), ComponentConnectionError> {
        let c = self
            .connections
            .get_mut(slot)
            .ok_or(ComponentConnectionError::UnknownComponent)?;
        if c.attempt
            .is_some_and(|(_, phase)| phase != ComponentConnectionPhase::Revoked)
        {
            return Err(ComponentConnectionError::Busy);
        }
        if c.role != ShellComponentRole::Bar || c.images.is_some() || c.sheet != Sheet::Ordinary {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        c.transport.prepare_panel_listener()?;
        c.sheet = Sheet::Prepared;
        Ok(())
    }

    pub(crate) fn cancel_sheet_listener(&mut self, slot: usize) {
        if let Some(c) = self.connections.get_mut(slot)
            && c.sheet == Sheet::Prepared
            && c.attempt
                .is_none_or(|(_, phase)| phase == ComponentConnectionPhase::Revoked)
        {
            c.transport.cancel_panel_listener();
            c.sheet = Sheet::Ordinary;
        }
    }

    pub(crate) fn select_sheet(
        &mut self,
        key: ComponentConnectionKey,
    ) -> Result<(), ComponentConnectionError> {
        self.require_phase(key, ComponentConnectionPhase::Reserved)?;
        let c = &mut self.connections[key.slot];
        if c.sheet != Sheet::Prepared {
            return Err(ComponentConnectionError::InvalidSelection);
        }
        c.sheet = Sheet::Selected(key.grant);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/support/component_sheet.rs"]
mod tests;
