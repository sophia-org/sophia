//! First drawing turn on the original binding and delivery only.
use super::{Delivery, PanelSheetBinding, ShellTransportConnection};

/// Comparison data from the verifier. Numbers alone do not authorize an import.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct InitialClaim {
    pub dev: u64,
    pub ino: u64,
    pub discovery: [u8; 128],
}

pub(super) enum Worker {
    Lost,
    Pending,
    Online,
}

// The socket can become readable before the worker reports online.
// Keep exactly one request until the normal worker wake.
pub(super) enum Initial {
    Opening,
    Sent(Delivery),
    Waiting(Delivery, InitialClaim),
    Confirmed,
    Closed,
}

impl Initial {
    pub(super) fn confirm(
        &mut self,
        wire: &mut ShellTransportConnection<'_>,
        binding: Option<&PanelSheetBinding>,
        worker: Worker,
        claim: InitialClaim,
    ) -> Result<bool, &'static str> {
        let sent = match std::mem::replace(self, Self::Closed) {
            Self::Sent(sent) => sent,
            Self::Waiting(sent, prior) if prior == claim => sent,
            _ => return Err("sheet_refused"),
        };
        match worker {
            Worker::Lost => return Err("sheet_refused"),
            Worker::Pending => {
                *self = Self::Waiting(sent, claim);
                return Ok(false);
            }
            Worker::Online => {}
        }
        let binding = binding.ok_or("sheet_refused")?;
        if !matches!(
            wire.initial_sheet_matches(binding, &claim.discovery),
            Ok(true)
        ) || !sent.matches(claim.dev, claim.ino)
        {
            return Err("sheet_refused");
        }
        *self = Self::Confirmed;
        Ok(true)
    }

    pub(super) fn confirmed(&self) -> bool {
        matches!(self, Self::Confirmed)
    }
}
