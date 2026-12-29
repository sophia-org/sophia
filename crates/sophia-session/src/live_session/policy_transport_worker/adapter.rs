//! Transport boundary for the existing WM driver. These are semantic records;
//! adapters own framing/assembly, not proposal settlement or scene state.
use super::driver::{PolicyAdmissionPermit, PolicyReceivePermit};
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct PolicyProfileAdmission {
    pub connection_epoch: u64,
    pub generation: u64,
    pub digest: [u8; 32],
    pub prepare_transaction: TransactionId,
    pub activate_transaction: TransactionId,
}

impl From<sophia_protocol::PolicyProfileIdentity> for PolicyProfileAdmission {
    fn from(identity: sophia_protocol::PolicyProfileIdentity) -> Self {
        Self {
            connection_epoch: identity.connection_epoch,
            generation: identity.profile_generation,
            digest: identity.profile_digest,
            prepare_transaction: TransactionId::from_raw(1),
            activate_transaction: TransactionId::from_raw(2),
        }
    }
}

pub(super) enum PolicyAdapterEvent {
    Negotiation(sophia_protocol::wm_files::WmFileNegotiationOffer),
    ProfileCompletion {
        kind: sophia_runtime::PolicyProfileHandoffKind,
        completion: sophia_protocol::PolicyProfileCompletion,
    },
    Projection(Box<PolicyProjectionProposal>),
    Configuration {
        transaction: TransactionId,
        configuration: PolicyConfiguration,
    },
    Dirty(sophia_protocol::PolicyDirtyRequest),
    SessionOperation {
        transaction: TransactionId,
        request: PolicySessionOperationRequest,
    },
}

pub(super) trait PolicyAdapter: Send + 'static {
    /// Success includes profile prepare/activate when requested. The driver
    /// cannot publish Negotiated before this admission finishes.
    fn admit(
        &mut self,
        admission: PolicyAdmissionPermit,
        connection_epoch: u64,
        profile: Option<PolicyProfileAdmission>,
    ) -> Result<(), String>;
    fn selected_capabilities(&self) -> u64;
    fn receive_within(
        &mut self,
        permit: PolicyReceivePermit,
        timeout: Duration,
    ) -> Result<PolicyAdapterEvent, String>;
    fn try_receive(
        &mut self,
        permit: PolicyReceivePermit,
    ) -> Result<Option<PolicyAdapterEvent>, String>;
    fn send(&mut self, command: &PolicyTransportCommand) -> Result<(), String>;
    /// Optional transport wakeup, never a second phase/settlement owner.
    fn stop_handle(&self) -> Option<Box<dyn PolicyAdapterStop>> {
        None
    }
    /// Opts into socket/readiness-driven idle service. The bell only wakes
    /// the driver; accepted commands remain in its existing bounded queue.
    /// None uses bounded channel polling for adapters without a wake handle.
    /// Returning Some requires overriding idle_receive with a blocking single
    /// turn. An incomplete opt-in fails closed instead of busy-polling.
    fn command_wake_handle(&self) -> Option<Box<dyn PolicyAdapterCommandWake>> {
        None
    }
    /// Exactly one blocking transport turn, then return to the command queue
    /// even when no semantic event was delivered. Never an active response wait.
    fn idle_receive(
        &mut self,
        _permit: PolicyReceivePermit,
        _cap: Duration,
    ) -> Result<Option<PolicyAdapterEvent>, String> {
        Err("adapter does not support readiness-driven idle".into())
    }
    fn disconnect(&mut self);
}

pub(super) trait PolicyAdapterStop: Send + Sync {
    fn stop(&self);
}

pub(super) trait PolicyAdapterCommandWake: Send + Sync {
    fn wake(&self);
}
