use crate::launch_origin::ProcessIdentity;
use sophia_protocol::{AuthorityClientId, ClientAdmissionContext, SurfaceId};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SessionLogoutDrainState {
    pub requested: bool,
    pub pending_input_deliveries: usize,
    pub pending_key_release_barriers: usize,
    pub pending_controls: usize,
    pub pending_wm_update: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionLogoutDrainDecision {
    Running,
    Draining,
    Complete,
}

pub fn session_logout_drain_decision(state: SessionLogoutDrainState) -> SessionLogoutDrainDecision {
    if !state.requested {
        return SessionLogoutDrainDecision::Running;
    }
    if state.pending_input_deliveries != 0
        || state.pending_key_release_barriers != 0
        || state.pending_controls != 0
        || state.pending_wm_update
    {
        return SessionLogoutDrainDecision::Draining;
    }
    SessionLogoutDrainDecision::Complete
}

#[derive(Clone, Copy, Debug)]
pub struct SessionQuiescence {
    #[cfg_attr(not(feature = "native-session"), allow(dead_code))]
    pub(crate) reason: &'static str,
    started_at: Instant,
    pub(crate) deadline: Instant,
    pub(crate) frontend_authority_drained: bool,
}

impl SessionQuiescence {
    pub fn new(reason: &'static str, now: Instant, timeout: Duration) -> Self {
        Self {
            reason,
            started_at: now,
            deadline: now + timeout,
            frontend_authority_drained: false,
        }
    }

    pub fn mark_frontend_authority_drained(&mut self) {
        self.frontend_authority_drained = true;
    }

    /// Accepted controls can outlive frontend EOF and the final layout commit.
    /// Settlement wins at the deadline; outstanding work never extends it.
    pub fn decision(
        &self,
        now: Instant,
        snapshot: SessionQuiescenceSnapshot,
    ) -> SessionQuiescenceDecision {
        if self.frontend_authority_drained
            && snapshot.pending_authority_batches == 0
            && snapshot.pending_coordinator_work == 0
            && snapshot.pending_controls == 0
            && !snapshot.cpu_update_pending
            && !snapshot.native_work_pending
        {
            SessionQuiescenceDecision::Complete
        } else if now >= self.deadline {
            SessionQuiescenceDecision::TimedOut
        } else {
            SessionQuiescenceDecision::Pending
        }
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started_at)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionQuiescenceSnapshot {
    pub pending_authority_batches: usize,
    pub pending_coordinator_work: usize,
    pub pending_controls: usize,
    pub cpu_update_pending: bool,
    pub native_work_pending: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionQuiescenceDecision {
    Pending,
    Complete,
    TimedOut,
}

/// How long programs may take to end after a logout.
pub const LOGOUT_WAIT: Duration = Duration::from_secs(5);

/// A connection, the admission that ends with it, and the process of Session's
/// own that made it.
#[derive(Clone, Copy, Debug)]
pub struct Program {
    pub client: AuthorityClientId,
    pub admission: Option<ClientAdmissionContext>,
    pub process: Option<ProcessIdentity>,
}

#[derive(Debug)]
struct OpenWindow {
    program: Program,
    surface: SurfaceId,
    asked: bool,
}

/// A logout asks every window that is open at that moment to close, once, and
/// waits for the programs that take the request.
#[derive(Debug)]
pub struct LogoutWait {
    started: Instant,
    windows: Vec<OpenWindow>,
    /// Why the wait is over.
    over: Option<&'static str>,
}

impl LogoutWait {
    pub fn new(now: Instant, windows: impl IntoIterator<Item = (Program, SurfaceId)>) -> Self {
        let windows = windows.into_iter().map(|(program, surface)| OpenWindow {
            program,
            surface,
            asked: false,
        });
        Self {
            started: now,
            windows: windows.collect(),
            over: None,
        }
    }

    /// The next window to ask.
    pub fn ask(&mut self) -> Option<(AuthorityClientId, SurfaceId)> {
        let window = self.windows.iter_mut().find(|window| !window.asked)?;
        window.asked = true;
        Some((window.program.client, window.surface))
    }

    /// A window that cannot be asked holds nothing up.
    pub fn cannot_ask(&mut self, surface: SurfaceId) {
        self.windows.retain(|window| window.surface != surface);
    }

    /// True once nothing is waited for. `ended` tells whether a program has
    /// ended; that its window is gone is not enough, as it may still be saving.
    /// `cut` ends the wait at once.
    pub fn step(
        &mut self,
        now: Instant,
        cut: Option<&'static str>,
        ended: impl Fn(Program) -> bool,
    ) -> bool {
        if self.over.is_none() {
            self.windows.retain(|window| !ended(window.program));
            self.over = if self.windows.is_empty() {
                Some("ended")
            } else if self.elapsed(now) >= LOGOUT_WAIT {
                Some("time")
            } else {
                cut
            };
        }
        self.over.is_some()
    }

    pub fn over(&self) -> Option<&'static str> {
        self.over
    }

    /// Programs that have not ended.
    pub fn left(&self) -> usize {
        let clients = self.windows.iter().map(|window| window.program.client);
        clients.collect::<BTreeSet<_>>().len()
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started)
    }
}
