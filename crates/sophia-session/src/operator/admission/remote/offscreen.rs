//! The remote holder and the only owner of its disposable desktop streams.
//! Local lock input and physical scanout never travel through these streams.
use super::*;
use sophia_protocol::{DeviceId, SeatId};

#[must_use]
pub struct Offscreen<'a> {
    attempt: Attempt<'a>,
    indicator: Indicator,
    control: DesktopControl,
    windows: Option<sophia_x_authority::XOffscreenWindows>,
}

impl<'a> Attempt<'a> {
    /// Call with the local poller's batch before any remote turn. Retain the
    /// owner's held-key set for matching releases after the attempt ends.
    pub fn preempt(
        &mut self,
        held: &mut std::collections::BTreeSet<(DeviceId, u32)>,
        events: &mut Vec<sophia_protocol::InputEventPacket>,
    ) {
        if !events.is_empty() {
            crate::live_session::preempt_operator(Some(&mut self.owner.seat), held, events);
            self.end();
        }
    }

    pub(super) fn activity_notice(&self) -> io::Result<LiveSessionNotice> {
        let policy = &self.owner.enrollment.policy;
        let Principal::HumanDevice(id) = policy.principal else {
            return Err(denied());
        };
        let line = if let Some(agent) = &self.owner.agent {
            let Principal::ConfinedAgent(recipient) = agent.statement.policy.principal else {
                return Err(denied());
            };
            let scope = dependent::scope(&agent.statement.policy)?;
            format!("Locked  |  Human {id}  |  Agent {recipient}  |  {scope}  |  Pause to stop")
        } else {
            let scope = dependent::scope(policy)?;
            format!("Locked  |  Remote human {id}  |  {scope}  |  Pause to stop")
        };
        LiveSessionNotice::lock_activity(self.cover.presented.epoch, line).ok_or_else(denied)
    }

    /// The owner passes the retired lock receipt after authentication. A
    /// failed handoff spends this attempt. Delegation requires the reviewed
    /// launch's private socket and returns no streams for the human relay.
    pub fn open(
        mut self,
        lock: &SessionLockState,
        cover: Cover,
        generation: u64,
        shown: PresentedSessionNotice<'_>,
        input: (SeatId, DeviceId),
        recipient: Option<&UnixStream>,
    ) -> io::Result<(Offscreen<'a>, Option<DesktopStreams>)> {
        self.turn(lock, Some(cover), generation, None)?;
        let Phase::Holder(notice) = &self.phase else {
            return Err(denied());
        };
        if !shown.confirms(notice) || !shown.locked_on(cover.owner.get(), cover.presented) {
            return Err(denied());
        }
        let Origin::Relay { custody, .. } = &self.peer.origin else {
            return Err(denied());
        };
        let (statement, peer) = match (&self.owner.agent, recipient) {
            (Some(agent), Some(wire))
                if matches!(&agent.peer.origin,
                Origin::Protected(worker) if worker.operator_connector(wire)) =>
            {
                (&agent.statement, &agent.peer)
            }
            (None, None) => (&self.owner.enrollment, &self.peer),
            _ => return Err(denied()),
        };
        let indicator = Indicator {
            statement: statement.clone(),
            visible: std::sync::OnceLock::new(),
        };
        let grant = self
            .owner
            .seat
            .issue_control(&indicator, peer, peer.custody(), self.deadline)?
            .desktop
            .ok_or_else(denied)?;
        indicator.watch(shown.watch()?)?;
        if self.owner.agent.is_some() {
            let OperatorCustody::Relay(watch) = custody.as_ref() else {
                return Err(denied());
            };
            indicator
                .visible
                .get()
                .ok_or_else(denied)?
                .watch_peer(watch.try_clone()?, self.peer.pidfd.try_clone()?)?;
        }
        let (control, streams) = grant.open(cover.topology.get(), input.0, input.1)?;
        let streams = if let Some(wire) = recipient {
            // No service turn runs until the complete handoff succeeds.
            for (tag, stream) in [(b'F', streams.frames), (b'I', streams.input)] {
                if let Some(stream) = stream {
                    crate::live_session::send_stream_with_flags(
                        wire,
                        tag,
                        stream,
                        rustix::net::SendFlags::DONTWAIT,
                    )?;
                }
            }
            None
        } else {
            Some(streams)
        };
        Ok((
            Offscreen {
                attempt: self,
                indicator,
                control,
                windows: None,
            },
            streams,
        ))
    }
}

impl Offscreen<'_> {
    /// An input view needs the locked X owner. A frame reader gets no ingress.
    pub fn view(
        &mut self,
        windows: Option<(sophia_x_authority::XOffscreenWindows, u64)>,
    ) -> io::Result<View> {
        match (self.indicator.statement.policy.desktop_access, windows) {
            (Some(DesktopAccess::Frames), None) => Ok(View::new(None)),
            (Some(DesktopAccess::InputAndFrames), Some((owner, epoch))) => {
                Ok(View::new(Some(self.take_windows(owner, epoch)?)))
            }
            _ => Err(denied()),
        }
    }

    /// Keep the one-shot ingress alive only for this authenticated holder.
    pub(crate) fn take_windows(
        &mut self,
        mut owner: sophia_x_authority::XOffscreenWindows,
        input_epoch: u64,
    ) -> io::Result<sophia_x_authority::XWindowIngress> {
        if self.windows.is_some()
            || self.attempt.owner.seat.grants.controller().is_none()
            || !self
                .indicator
                .statement
                .policy
                .desktop_access
                .is_some_and(DesktopAccess::input)
        {
            return Err(denied());
        }
        let ingress = owner.take(input_epoch).map_err(|_| denied())?;
        self.windows = Some(owner);
        Ok(ingress)
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn lease_deadline(&self) -> Instant {
        self.attempt.deadline
    }

    #[cfg(feature = "operator-trial")]
    pub(crate) fn relay_live(&self) -> bool {
        self.attempt.peer.live(&self.attempt.owner.seat.ingress)
    }

    /// Ordinary input stays available to the lock. Pause is consumed locally.
    pub fn preempt(
        &mut self,
        held: &mut std::collections::BTreeSet<(DeviceId, u32)>,
        events: &mut Vec<sophia_protocol::InputEventPacket>,
    ) {
        if !events.is_empty() {
            self.windows = None;
            self.attempt.preempt(held, events);
            self.control.stop();
        }
    }

    /// Session supplies only the separate application composition and its
    /// matching routes. Run one bounded desktop turn after local takeover,
    /// including idle turns. No desktop service may outlive this borrow.
    pub fn turn<T>(
        &mut self,
        lock: &SessionLockState,
        cover: Option<Cover>,
        generation: u64,
        service: impl FnOnce(&mut DesktopControl) -> io::Result<T>,
    ) -> io::Result<T> {
        let result = self
            .attempt
            .turn(lock, cover, generation, None)
            .and_then(|_| {
                self.attempt.owner.seat.grants.check_controller()?;
                service(&mut self.control)
            });
        if result.is_err() {
            self.stop();
        }
        result
    }

    /// End authority before local authentication. Retry until the original
    /// target accepts the reserved releases, even if a stream has ended.
    pub fn stop(&mut self) -> bool {
        self.windows = None;
        self.attempt.end();
        self.control.stop()
    }
}

impl Drop for Offscreen<'_> {
    fn drop(&mut self) {
        self.stop();
    }
}
