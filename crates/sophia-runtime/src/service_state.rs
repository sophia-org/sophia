//! One granted service: who may publish now, what readers may see and when a
//! provider has failed. Connections, journals and processes belong to their
//! owners, which supply every fact and the clock. The rules are those of
//! `docs/sophia-service-files.md`.
use std::time::{Duration, Instant};

use sophia_9p::Errno;
use sophia_protocol::service_files::{
    SERVICE_FILE_INTERVAL_MS, SERVICE_FILE_SILENCE_MS, ServiceId, ServiceState,
};

/// The least time between two accepted candidates. Volume is quicker, so that a
/// slider can follow.
const fn interval(service: ServiceId) -> Duration {
    match service {
        ServiceId::System
        | ServiceId::Battery
        | ServiceId::Network
        | ServiceId::Session
        | ServiceId::Power
        | ServiceId::Theme
        | ServiceId::Settings => Duration::from_millis(SERVICE_FILE_INTERVAL_MS as u64),
        ServiceId::Volume => Duration::from_millis(100),
    }
}

/// How long a provider may be silent before its facts are withdrawn, and
/// before it has failed. A battery changes slowly, and reading it costs power.
const fn silence(service: ServiceId) -> (Duration, Duration) {
    match service {
        ServiceId::System | ServiceId::Network => (
            Duration::from_millis(SERVICE_FILE_SILENCE_MS as u64),
            Duration::from_secs(30),
        ),
        ServiceId::Battery
        | ServiceId::Volume
        | ServiceId::Session
        | ServiceId::Power
        | ServiceId::Theme
        | ServiceId::Settings => (Duration::from_secs(30), Duration::from_secs(90)),
    }
}

const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];
const STEADY_RUN: Duration = Duration::from_secs(600);

/// What the provider connection must be told. Generations start at 1 on each
/// connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceDemand {
    pub generation: u64,
    pub active: bool,
}

#[derive(Clone, Copy, Debug)]
struct Provider {
    epoch: u64,
    demand: ServiceDemand,
    /// When the current demand began.
    asked: Instant,
    accepted: Option<Instant>,
}

impl Provider {
    /// Silence counts from the later of the current demand and the last
    /// accepted candidate.
    fn heard(&self) -> Instant {
        self.accepted.map_or(self.asked, |at| at.max(self.asked))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ServiceHealth {
    #[default]
    Running,
    /// The provider has been silent too long. Retire its launch.
    Failed,
}

#[derive(Debug)]
pub struct GrantedService<T> {
    interval: Duration,
    silence: Duration,
    failed_silence: Duration,
    locked: bool,
    readers: usize,
    provider: Option<Provider>,
    state: ServiceState<T>,
    revision: u64,
}

impl<T: Copy> GrantedService<T> {
    pub fn new(service: ServiceId, locked: bool) -> Self {
        let (silence, failed_silence) = silence(service);
        Self {
            interval: interval(service),
            silence,
            failed_silence,
            locked,
            readers: 0,
            provider: None,
            state: ServiceState::Waiting,
            revision: 1,
        }
    }

    /// The current state. Its revision changes whenever the state is replaced.
    pub fn current(&self) -> (u64, ServiceState<T>) {
        (self.revision, self.state)
    }

    /// Whether readers may be told about, or open, the current state.
    pub fn published(&self) -> bool {
        !self.locked
    }

    pub fn demand(&self) -> Option<ServiceDemand> {
        self.provider.map(|provider| provider.demand)
    }

    pub fn set_locked(&mut self, locked: bool, now: Instant) {
        self.locked = locked;
        self.settle(now);
    }

    pub fn readers(&self) -> usize {
        self.readers
    }

    /// The number of negotiated readers that hold this service's grant.
    pub fn set_readers(&mut self, readers: usize, now: Instant) {
        self.readers = readers;
        self.settle(now);
    }

    /// A provider connection has negotiated. Its predecessor must have ended.
    pub fn provider_ready(&mut self, epoch: u64, now: Instant) -> Result<(), Errno> {
        if epoch == 0 || self.provider.is_some() {
            return Err(Errno::EINVAL);
        }
        self.provider = Some(Provider {
            epoch,
            demand: ServiceDemand {
                generation: 1,
                active: self.wanted(),
            },
            asked: now,
            accepted: None,
        });
        Ok(())
    }

    /// The provider's connection or launch ended. A late report about an
    /// earlier connection changes nothing.
    pub fn provider_ended(&mut self, epoch: u64) {
        if self
            .provider
            .is_some_and(|provider| provider.epoch == epoch)
        {
            self.provider = None;
            if !matches!(self.state, ServiceState::Waiting) {
                self.replace(ServiceState::Waiting);
            }
        }
    }

    /// Accept one candidate and replace the state in the same step. The export
    /// recognizes an exact replay before it calls this.
    pub fn submit(
        &mut self,
        epoch: u64,
        demand_generation: u64,
        state: ServiceState<T>,
        now: Instant,
    ) -> Result<(), Errno> {
        self.expire(now);
        let provider = self
            .provider
            .as_mut()
            .filter(|provider| {
                provider.epoch == epoch
                    && provider.demand.active
                    && provider.demand.generation == demand_generation
            })
            .ok_or(Errno::ESTALE)?;
        if provider
            .accepted
            .is_some_and(|at| now.saturating_duration_since(at) < self.interval)
        {
            return Err(Errno::EAGAIN);
        }
        provider.accepted = Some(now);
        self.replace(state);
        self.settle(now);
        Ok(())
    }

    /// Withdraw facts whose provider has gone quiet. Call this at the time
    /// `deadline` gives, even when no peer sends anything.
    pub fn expire(&mut self, now: Instant) -> ServiceHealth {
        let Some(provider) = self.provider.filter(|provider| provider.demand.active) else {
            return ServiceHealth::Running;
        };
        let silent = now.saturating_duration_since(provider.heard());
        if silent >= self.silence && matches!(self.state, ServiceState::Available(_)) {
            self.replace(ServiceState::Waiting);
        }
        if silent >= self.failed_silence {
            ServiceHealth::Failed
        } else {
            ServiceHealth::Running
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        let provider = self.provider.filter(|provider| provider.demand.active)?;
        let limit = if matches!(self.state, ServiceState::Available(_)) {
            self.silence
        } else {
            self.failed_silence
        };
        Some(provider.heard() + limit)
    }

    fn wanted(&self) -> bool {
        !self.locked && self.readers > 0 && !matches!(self.state, ServiceState::Unsupported)
    }

    fn settle(&mut self, now: Instant) {
        let wanted = self.wanted();
        if let Some(provider) = &mut self.provider
            && provider.demand.active != wanted
        {
            provider.demand = ServiceDemand {
                generation: provider.demand.generation + 1,
                active: wanted,
            };
            provider.asked = now;
        }
        if !wanted && matches!(self.state, ServiceState::Available(_)) {
            self.replace(ServiceState::Waiting);
        }
    }

    fn replace(&mut self, state: ServiceState<T>) {
        self.state = state;
        self.revision += 1;
    }
}

/// How often one provider may fail in a session. The supervisor reaps a failed
/// launch before it asks for the next, and reports each launch once.
#[derive(Debug, Default)]
pub struct ServiceRetry {
    failures: usize,
    ready: Option<Instant>,
}

impl ServiceRetry {
    pub fn negotiated(&mut self, now: Instant) {
        self.ready = Some(now);
    }

    /// The delay before the next launch, or `None` when the service has
    /// stopped until the next session.
    pub fn failed(&mut self, now: Instant) -> Option<Duration> {
        let steady = self
            .ready
            .take()
            .is_some_and(|ready| now.saturating_duration_since(ready) >= STEADY_RUN);
        if steady {
            self.failures = 0;
        }
        let delay = RETRY_DELAYS.get(self.failures).copied();
        self.failures += 1;
        delay
    }
}
