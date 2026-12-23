//! Authority for a single, explicitly registered post-login operation.
//! Keep the checkpoint away from the ordinary control and unlock paths.
use super::*;
use sophia_protocol::{DeviceId, SeatId};
use std::sync::mpsc::{self, Receiver, SyncSender};

#[path = "../../../../tests/support/operator_remote_pair.rs"]
pub(crate) mod tests;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    pub device: NonZeroU64,
    pub device_key: [u8; 32],
    pub host_key_sha256: [u8; 32],
    pub expires_unix: u64,
    pub lease_ms: NonZeroU64,
    pub agent: Option<Agent>,
}

/// Pinned by the protected login profile. The signed launch channel
/// identifies the application separately from the agent credential.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Agent {
    pub id: NonZeroU64,
    pub key: [u8; 32],
    pub app: NonZeroU64,
    pub namespace: NonZeroU64,
    pub audience: NonZeroU64,
    pub sha256: [u8; 32],
}

impl Agent {
    pub(crate) fn channel(self, launch: u64) -> Channel {
        Channel::Launch {
            principal: self.app.get(),
            namespace: self.namespace.get(),
            launch,
            audience: self.audience.get(),
        }
    }

    pub(super) fn policy(self, human: &Policy) -> Policy {
        Policy {
            principal: Principal::ConfinedAgent(self.id),
            key: self.key,
            desktop_access: Some(DesktopAccess::Frames),
            ..human.clone()
        }
    }
}

impl Selection {
    pub(crate) fn validate(&self) -> io::Result<()> {
        if self.device_key == [0; 32]
            || self.host_key_sha256 == [0; 32]
            || self.agent.is_some_and(|a| {
                a.key == [0; 32]
                    || a.key == self.device_key
                    || a.sha256 == [0; 32]
                    || a.namespace.get() != 2
            })
            || Duration::from_millis(self.lease_ms.get()) > MAX_LEASE
        {
            return Err(denied());
        }
        remaining(self.expires_unix).map(drop)
    }

    pub(super) fn policy(self, generation: u64) -> Policy {
        Policy {
            principal: Principal::HumanDevice(self.device),
            key: self.device_key,
            expires_unix: self.expires_unix,
            profile: OperatorProfile::Operator,
            consent: AssistantConsent::AskEveryTime,
            commands: ControlCatalog {
                generation,
                commands: vec![],
            },
            inspection: None,
            window_access: None,
            desktop_access: Some(DesktopAccess::InputAndFrames),
        }
    }
}

/// Review and Attempt consume their seat even on failure. Give the exclusive
/// owner back to the clean-shutdown path, never to another admission.
pub(crate) struct Registration {
    inner: Option<Box<AuthenticatedSeat>>,
    closing: SyncSender<Box<AuthenticatedSeat>>,
    enrolling: Option<(OwnedFd, Arc<OperatorCustody>)>,
}

impl std::ops::Deref for Registration {
    type Target = AuthenticatedSeat;

    fn deref(&self) -> &Self::Target {
        self.inner.as_ref().expect("returned only in Drop")
    }
}

impl std::ops::DerefMut for Registration {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.inner.as_mut().expect("returned only in Drop")
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(mut seat) = self.inner.take() {
            seat.interrupt();
            // Creation starts empty. No record survives a missing device receipt.
            if self.enrolling.is_some() {
                while let Some(record) = seat.records.last() {
                    seat.remove(record.policy.principal);
                }
            }
            let _ = self.closing.try_send(seat);
        }
    }
}

impl Registration {
    pub(crate) fn new(
        seat: AuthenticatedSeat,
    ) -> io::Result<(Self, Receiver<Box<AuthenticatedSeat>>)> {
        if seat.grants.desktop != Desktop::RemoteOnly
            || seat.console.is_some()
            || seat.checkpoint.is_none()
            || seat.return_receipt.is_none()
            || seat.started
        {
            return Err(denied());
        }
        let (closing, closed) = mpsc::sync_channel(1);
        Ok((
            Self {
                inner: Some(Box::new(seat)),
                closing,
                enrolling: None,
            },
            closed,
        ))
    }

    pub(crate) fn enroll(
        &mut self,
        selection: Selection,
        peer: Peer,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<()> {
        selection.validate()?;
        if !self.records.is_empty()
            || self.last != 0
            || !matches!(
                peer.origin,
                Origin::Relay { purpose: Some(Purpose::Enroll), host_key_sha256, .. }
                    if host_key_sha256 == selection.host_key_sha256
            )
        {
            return Err(denied());
        }
        self.enrolling = Some((peer.pidfd.try_clone()?, peer.custody()));
        self.reserve(
            Request::Enroll(selection.policy(catalog.generation)),
            peer,
            lock,
            catalog,
            None,
        )
    }

    // The first confirmation consumes its Peer. Keep checking the original
    // transport while the second proof and local review are outstanding.
    pub(crate) fn check_device(&self) -> io::Result<()> {
        let (pid, watch) = self.enrolling.as_ref().ok_or_else(denied)?;
        OperatorCommands::check_peer(pid)?;
        watch.live().then_some(()).ok_or_else(denied)
    }

    pub(crate) fn acknowledge(mut self, selection: Selection) -> io::Result<()> {
        self.registered(selection)?;
        self.enrolling = None;
        Ok(())
    }

    pub(crate) fn enroll_agent(
        &mut self,
        selection: Selection,
        worker: WorkerAuthority,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<()> {
        let agent = selection.agent.ok_or_else(denied)?;
        let [human] = self.records.as_slice() else {
            return Err(denied());
        };
        self.check_device()?;
        if self.last != 1
            || human.generation != 1
            || human.policy != selection.policy(catalog.generation)
            || human.source != EnrollmentSource::Ssh(selection.host_key_sha256)
            || self.launch_channel(&worker)?.source() != agent.channel(1).source()
        {
            return Err(denied());
        }
        let policy = agent.policy(&human.policy);
        let peer = self.protected_peer(worker)?;
        self.reserve(Request::Enroll(policy), peer, lock, catalog, None)
    }

    pub(crate) fn confirm_enrollment(
        &mut self,
        shown: PresentedSessionNotice<'_>,
        lock: &SessionLockState,
        catalog: &ControlCatalog,
    ) -> io::Result<()> {
        let pending = self.pending.as_ref().ok_or_else(denied)?;
        if pending.statement.purpose != Purpose::Enroll {
            return Err(denied());
        }
        let statement = pending.statement.clone();
        self.settle_visible(
            shown,
            &statement,
            Decision::ConfirmEnrollment,
            lock,
            catalog,
        )
        .map(drop)
    }

    fn registered(&self, selection: Selection) -> io::Result<&Record> {
        selection.validate()?;
        let record = self
            .record(Principal::HumanDevice(selection.device))
            .ok_or_else(denied)?;
        if record.generation != 1
            || record.source != EnrollmentSource::Ssh(selection.host_key_sha256)
            || record.policy != selection.policy(record.policy.commands.generation)
            || !self.retired.is_empty()
            || self.records.len() != 1 + usize::from(selection.agent.is_some())
        {
            return Err(denied());
        }
        if let Some(agent) = selection.agent {
            let policy = agent.policy(&record.policy);
            let other = self.record(policy.principal).ok_or_else(denied)?;
            if other.generation != 2
                || other.source != agent.channel(1).source()
                || other.policy != policy
            {
                return Err(denied());
            }
        }
        Ok(record)
    }

    /// Restored records contain only the host digest. The empty transport
    /// field cannot be signed. Approval::begin must obtain a fresh SSH ID.
    pub(crate) fn review(
        self,
        selection: Selection,
        lock: &SessionLockState,
        generation: u64,
        user: String,
        verifier: SessionClient,
        worker: Option<WorkerAuthority>,
    ) -> io::Result<Review<'static>> {
        let record = self.registered(selection)?;
        let agent = match (selection.agent, worker) {
            (None, None) => None,
            (Some(agent), Some(worker)) => Some((Principal::ConfinedAgent(agent.id), worker)),
            _ => return Err(denied()),
        };
        let enrollment = Statement {
            purpose: Purpose::Enroll,
            seat: self.seat,
            session: self.session,
            attempt: record.generation,
            credential: record.generation,
            lock_epoch: lock.last_lock_epoch(),
            desktop: Desktop::RemoteOnly,
            policy: record.policy.clone(),
            channel: Channel::Ssh {
                host_key_sha256: selection.host_key_sha256,
                session_id: vec![],
            },
            lease_ms: 0,
            window: None,
        };
        let mut review = Seat::Registered(self).review_remote(
            &enrollment,
            agent,
            lock,
            selection.lease_ms.get(),
            user,
            || Ok(verifier),
        )?;
        // The restored policy matched exactly. Its command list is empty.
        // Pin this login's catalog in the new proof only, never in the store.
        review.approval.enrollment.policy.commands.generation = generation;
        if let Some(agent) = &mut review.approval.agent {
            agent.statement.policy.commands.generation = generation;
        }
        Ok(review)
    }
}

/// The selected sysfs node and the live libinput inventory must agree.
pub(crate) struct Confirmation {
    keys: Vec<(SeatId, DeviceId)>,
    gesture: Option<owner::Gesture>,
}

impl Confirmation {
    pub(crate) fn new(
        seat: SeatId,
        selected: &[DeviceId],
        inventory: &[sophia_backend_live::NativeLibinputDeviceRecord],
    ) -> io::Result<Self> {
        let keys: Vec<_> = owner::review_keyboards(seat, selected, inventory).collect();
        if !seat.is_valid() || keys.is_empty() {
            return Err(denied());
        }
        Ok(Self {
            keys,
            gesture: None,
        })
    }

    pub(crate) fn reset(&mut self) {
        self.gesture = None;
    }

    pub(crate) fn presented(&mut self) -> bool {
        matches!(
            self.gesture
                .get_or_insert_with(|| owner::Gesture::Waiting(owner::monotonic_ms())),
            owner::Gesture::Confirmed
        )
    }

    pub(crate) fn key(&mut self, seat: SeatId, device: DeviceId, pressed: bool, time: u64) -> bool {
        self.keys.contains(&(seat, device))
            && self.gesture.as_mut().is_some_and(|gesture| {
                u32::try_from(time).is_ok_and(|at| {
                    gesture
                        .advance(device, pressed, at, owner::monotonic_ms())
                        .is_ok()
                })
            })
    }
}
