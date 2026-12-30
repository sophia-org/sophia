//! Private supplied-stream startup join. This is not a complete runtime adapter:
//! atomic snapshot/Cycle publication and launch selection are separate joins.
use super::super::adapter::PolicyProfileAdmission;
use super::super::driver::{PolicyAdmissionPermit, PolicyProfilePermit};
use super::typed_codec::{TypedFileCodec, codec_error};
use super::*;
use sophia_protocol::PolicyProfileIdentity;
use sophia_runtime::{
    PolicyProfileHandoffEffect, PolicyProfileHandoffIo, PolicyProfileHandoffKind,
    PolicyProfileIoError, activate_policy_profile_handoff, select_policy_capabilities,
};

// Unlike legacy per-read socket timeouts these are absolute receive budgets.
// Fragments, event reads and ACKs do not renew them.
const OFFER_RESPONSE_BUDGET: Duration = super::super::POLICY_CLIENT_RESPONSE_DEADLINE;
const PROFILE_RESPONSE_BUDGET: Duration = super::super::POLICY_CLIENT_RESPONSE_DEADLINE;

pub(super) struct FileStartup {
    reactor: Option<NinePReactor<TypedFileCodec>>,
    #[cfg(target_os = "linux")]
    endpoint: Option<super::pending::PendingEndpoint>,
    cancellation: Arc<NinePCancellation>,
    epoch: u64,
    limits: WmFileLimits,
    #[cfg(target_os = "linux")]
    authentication: Option<Box<dyn FileAuthenticationFactory>>,
}
impl Drop for FileStartup {
    fn drop(&mut self) {
        self.close();
    }
}
impl FileStartup {
    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }
    pub(super) fn reactor(&self) -> Result<&NinePReactor<TypedFileCodec>, String> {
        self.reactor
            .as_ref()
            .ok_or_else(|| "WM file connection closed".into())
    }
    pub(super) fn reactor_mut(&mut self) -> Result<&mut NinePReactor<TypedFileCodec>, String> {
        self.reactor
            .as_mut()
            .ok_or_else(|| "WM file connection closed".into())
    }
    pub(super) fn close(&mut self) {
        self.cancellation.handle().stop();
        if let Some(mut reactor) = self.reactor.take() {
            reactor.owner_mut().revoke();
        }
        #[cfg(target_os = "linux")]
        self.endpoint.take();
    }
    pub(super) fn stop_handle(&self) -> Box<dyn PolicyAdapterStop> {
        self.cancellation.handle()
    }
    pub(super) fn command_wake_handle(&self) -> Box<dyn PolicyAdapterCommandWake> {
        self.cancellation.command_handle()
    }
    /// Adopt a single supervisor-created stream. The private transport
    /// always requires an authentication owner, even in headless tests.
    #[cfg(any(test, target_os = "macos", feature = "experimental-linux-wm"))]
    pub(super) fn private(
        stream: UnixStream,
        epoch: u64,
        limits: WmFileLimits,
        qids: WmQids,
        authentication: Box<dyn FileAuthenticationFactory>,
        policy: Option<Arc<[u8]>>,
        checkpoint: Option<checkpoint::Checkpoint>,
    ) -> Result<Self, String> {
        let cancellation = NinePCancellation::new();
        if checkpoint.is_some() && policy.is_none() {
            return Err("private checkpoint requires an in-memory policy".into());
        }
        let mut owner = WmFiles::awaiting_negotiation(epoch, limits, qids, TypedFileCodec)
            .map_err(|e| format!("WM file limits: {e:?}"))?
            .with_policy(policy)?;
        owner.checkpoint = checkpoint;
        let reactor = NinePReactor::adopt_with_authentication(
            stream,
            owner,
            cancellation.clone(),
            Some(authentication),
        )?;
        Ok(Self {
            reactor: Some(reactor),
            #[cfg(target_os = "linux")]
            endpoint: None,
            #[cfg(target_os = "linux")]
            authentication: None,
            cancellation,
            epoch,
            limits,
        })
    }
    #[cfg(target_os = "linux")]
    pub(super) fn pending(
        endpoint: sophia_runtime::RoleEndpoint,
        supervisor: &sophia_runtime::ProcessSupervisor,
        epoch: u64,
        limits: WmFileLimits,
        qids: WmQids,
        authentication: Option<Box<dyn FileAuthenticationFactory>>,
    ) -> Result<Self, String> {
        let endpoint = super::pending::PendingEndpoint::authorize(endpoint, supervisor, qids)?;
        Ok(Self {
            reactor: None,
            endpoint: Some(endpoint),
            cancellation: NinePCancellation::new(),
            epoch,
            limits,
            authentication,
        })
    }
    pub(super) fn admit(
        &mut self,
        admission: PolicyAdmissionPermit,
        profile: Option<PolicyProfileAdmission>,
    ) -> Result<(), String> {
        let result = self.admit_inner(admission, profile);
        if result.is_err() {
            // Drop the adopted socket as well as revoking all retained fids.
            self.close();
        }
        result
    }
    fn admit_inner(
        &mut self,
        admission: PolicyAdmissionPermit,
        profile: Option<PolicyProfileAdmission>,
    ) -> Result<(), String> {
        if self.limits.profile_required != profile.is_some()
            || profile.is_some_and(|p| p.connection_epoch != self.epoch)
        {
            return Err("WM file supplied profile identity mismatch".into());
        }
        #[cfg(target_os = "linux")]
        if self.reactor.is_none() {
            let endpoint = self.endpoint.as_mut().ok_or("WM file admission closed")?;
            let (stream, qids) = endpoint.accept(
                &self.cancellation,
                Instant::now() + super::super::POLICY_CLIENT_RESPONSE_DEADLINE,
            )?;
            let owner =
                WmFiles::awaiting_negotiation(self.epoch, self.limits, qids, TypedFileCodec)
                    .map_err(|e| format!("WM file limits: {e:?}"))?;
            self.reactor = Some(NinePReactor::adopt_with_authentication(
                stream,
                owner,
                self.cancellation.clone(),
                self.authentication.take(),
            )?);
        }
        let reactor = self.reactor.as_mut().ok_or("WM file admission closed")?;
        if reactor.owner_mut().selected_capabilities().is_some() {
            return Err("WM file already negotiated".into());
        }
        let (offer_permit, profile_permit) = admission.negotiate();
        let Some(PolicyAdapterEvent::Negotiation(offer)) =
            reactor.receive(offer_permit, OFFER_RESPONSE_BUDGET)?
        else {
            return Err("WM file negotiation response deadline or kind".into());
        };
        let selected = select_policy_capabilities(
            offer.required_capabilities | offer.optional_capabilities,
            self.limits.capability_ceiling,
            profile.is_some(),
        );
        if offer.required_capabilities & !selected != 0 {
            return Err("WM file required capabilities unavailable".into());
        }
        reactor
            .owner_mut()
            .bind_selected(selected)
            .map_err(|e| format!("WM file selection: {e:?}"))?;
        // Use the canonical owner's selected value for every outgoing/incoming
        // codec after the one-time binding, not a separately cached selection.
        let selected = reactor
            .owner_mut()
            .selected_capabilities()
            .expect("bound above");
        reactor.send_encoded(WmFileKind::Negotiated, |header| {
            encode_wm_file_negotiated(header, selected).map_err(codec_error)
        })?;
        if let Some(profile) = profile {
            let identity = PolicyProfileIdentity::new(
                profile.connection_epoch,
                profile.generation,
                profile.digest,
            )
            .map_err(|e| format!("WM file profile: {e:?}"))?;
            let mut io = FileProfileIo {
                reactor,
                permission: profile_permit,
                pending: None,
            };
            activate_policy_profile_handoff(
                &mut io,
                identity,
                profile.prepare_transaction,
                profile.activate_transaction,
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

struct FileProfileIo<'a> {
    reactor: &'a mut NinePReactor<TypedFileCodec>,
    permission: PolicyProfilePermit,
    // One in-flight reducer effect, not a second handoff state machine.
    pending: Option<PolicyReceivePermit>,
}
impl PolicyProfileHandoffIo for FileProfileIo<'_> {
    type Error = PolicyProfileIoError;
    fn send_profile_effect(
        &mut self,
        effect: PolicyProfileHandoffEffect,
    ) -> Result<(), PolicyProfileIoError> {
        if self.pending.is_some() {
            return Err(PolicyProfileIoError::ProfileCompletionOutOfPhase);
        }
        let selected = self
            .reactor
            .owner_mut()
            .selected_capabilities()
            .ok_or(PolicyProfileIoError::ProfileCompletionOutOfPhase)?;
        let kind = match effect.kind {
            PolicyProfileHandoffKind::Prepare => WmFileKind::ProfilePrepare,
            PolicyProfileHandoffKind::Activate => WmFileKind::ProfileActivate,
            PolicyProfileHandoffKind::Rollback => WmFileKind::ProfileRollback,
        };
        self.reactor
            .send_encoded(kind, |header| {
                encode_wm_file_profile_command(header, effect.command, selected)
                    .map_err(codec_error)
            })
            .map_err(PolicyProfileIoError::Io)?;
        self.pending = Some(self.permission.completion(effect));
        Ok(())
    }
    fn receive_profile_completion(
        &mut self,
    ) -> Result<
        Option<(
            PolicyProfileHandoffKind,
            sophia_protocol::PolicyProfileCompletion,
        )>,
        PolicyProfileIoError,
    > {
        let permit = self
            .pending
            .take()
            .ok_or(PolicyProfileIoError::ProfileCompletionOutOfPhase)?;
        match self
            .reactor
            .receive(permit, PROFILE_RESPONSE_BUDGET)
            .map_err(PolicyProfileIoError::Io)?
        {
            Some(PolicyAdapterEvent::ProfileCompletion { kind, completion }) => {
                Ok(Some((kind, completion)))
            }
            _ => Err(PolicyProfileIoError::ProfileCompletionOutOfPhase),
        }
    }
}

#[path = "../../../../tests/support/policy_file_startup.rs"]
pub(super) mod tests;
