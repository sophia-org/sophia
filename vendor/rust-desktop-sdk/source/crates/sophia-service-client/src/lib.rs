//! One host services connection, as a provider or a reader. The contract is
//! `spec/sophia-service-files.md`.
//!
//! The caller authenticates first, then hands over the connection and drives
//! [`Session::dispatch`] with its own monotonic milliseconds. The session
//! acknowledges events itself, because an event here only announces the
//! newest value. It never reconnects or repeats a candidate.
pub use sophia_service_protocol as protocol;

use protocol::{
    Action, ActionOutcome, BatteryFacts, Choices, Contents, Event, INTERVAL_MS, Invalid,
    MAX_CONTENTS_RECORD_BYTES, MAX_RECORD_BYTES, NetworkFacts, PowerAction, PowerFacts, Profile,
    SILENCE_MS, Service, SessionAction, SessionFacts, State, SystemFacts, VOLUME_INTERVAL_MS,
    Volume, VolumeFacts, decode_api, decode_battery, decode_contents, decode_event, decode_limits,
    decode_network, decode_power, decode_session, decode_system, decode_volume, encode_ack,
    encode_action_outcome, encode_battery_snapshot, encode_negotiate, encode_network_snapshot,
    encode_power_action, encode_power_snapshot, encode_session_action, encode_snapshot,
    encode_submit, encode_volume_action, encode_volume_snapshot,
};
use sophia_9p_client::pipeline::{IoBudget, IoInterest, Pipeline, PipelineError, Reply};
use sophia_9p_records::{Fid, QidKind, Tag};
use std::os::fd::{AsFd, BorrowedFd};

/// The wire's error numbers, whatever the host's own numbers are.
const EAGAIN: u32 = 11;
const ESTALE: u32 = 116;
const EACCES: u32 = 13;
const EINVAL: u32 = 22;
/// Between offers while an earlier provider connection has yet to end.
const NEGOTIATE_RETRY_MS: u64 = 50;
/// Between opens while a lock hides the object. A new announcement ends the
/// wait at once, so this only covers one read too late to be announced again.
const LOCKED_RETRY_MS: u64 = 10_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Wire(PipelineError),
    /// Session refused a request with this wire error number.
    Remote(u32),
    /// Session broke the contract.
    Protocol,
    /// Negotiation or a reply took too long.
    Deadline,
    /// Session supports no revision that this client does.
    Refused,
    Closed,
    /// The caller's clock went backward. The session is unchanged.
    ClockRegression,
    /// The call or its values are not allowed. The session is unchanged.
    Invalid,
    /// Not yet. [`Session::publish_at`] says when. The session is unchanged.
    Busy,
    /// That demand is no longer current. The session is unchanged.
    Stale,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wire(error) => write!(f, "service connection: {error}"),
            Self::Remote(errno) => write!(f, "service request refused with error {errno}"),
            Self::Protocol => f.write_str("service files broke their contract"),
            Self::Deadline => f.write_str("service files did not answer in time"),
            Self::Refused => f.write_str("service files support no revision that this client does"),
            Self::Closed => f.write_str("service session is closed"),
            Self::ClockRegression => f.write_str("the supplied clock went backward"),
            Self::Invalid => f.write_str("invalid service request"),
            Self::Busy => f.write_str("too soon to publish"),
            Self::Stale => f.write_str("the demand is no longer current"),
        }
    }
}

impl std::error::Error for Error {}

impl From<PipelineError> for Error {
    fn from(error: PipelineError) -> Self {
        Self::Wire(error)
    }
}

/// Bytes from Session that do not decode.
impl From<Invalid> for Error {
    fn from(_: Invalid) -> Self {
        Self::Protocol
    }
}

/// Whether a provider should sample. Discard earlier readings on every new
/// generation, even an active one that follows another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Demand {
    pub generation: u64,
    pub active: bool,
}

/// The current object of one service.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Object<T> {
    pub generation: u64,
    pub state: State<T>,
}

pub type System = Object<SystemFacts>;
pub type Battery = Object<BatteryFacts>;
pub type Network = Object<NetworkFacts>;

/// How far a reader has got with one service.
#[derive(Default)]
struct Progress {
    announced: u64,
    /// The newest announcement when the current read began.
    expected: u64,
    fetched: u64,
    retry_at: Option<u64>,
}

impl Progress {
    fn behind(&self) -> bool {
        self.announced > self.fetched
    }
}

/// An action that Session asks a provider to perform, at most once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Perform {
    pub id: u64,
    pub action: Action,
}

/// The same for a provider of `power`. Session has already asked the person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PerformPower {
    pub id: u64,
    pub action: PowerAction,
}

/// Where a reader's last action stands. Whatever it says, show only what the
/// next object reports, and never send the action again by yourself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionStatus {
    /// Sent, without a result yet.
    Pending,
    /// Session did not take it, because another is outstanding. A user's newer
    /// choice may be sent.
    Busy,
    /// Session did not take it: the screen is locked, or the target is no
    /// longer what was shown.
    Stale,
    /// Session did not take it: there is no action grant, or the device does
    /// not accept that change.
    NotAllowed,
    Ended(ActionOutcome),
}

/// What became of the last candidate. Only `Accepted` changed the service.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Accepted,
    /// Session was not ready for another one.
    TooSoon,
    /// The demand it answered had changed.
    Stale,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum File {
    Api,
    Limits,
    Events,
    Ack,
    Submit,
    Transaction,
    Service(Service),
}

impl File {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Api => b"api",
            Self::Limits => b"limits",
            Self::Events => b"events",
            Self::Ack => b"ack",
            Self::Submit => b"submit",
            Self::Transaction => b"transaction",
            Self::Service(Service::System) => b"system",
            Self::Service(Service::Battery) => b"battery",
            Self::Service(Service::Volume) => b"volume",
            Self::Service(Service::Network) => b"network",
            Self::Service(Service::Session) => b"session",
            Self::Service(Service::Power) => b"power",
            Self::Service(Service::Theme) => b"theme",
            Self::Service(Service::Settings) => b"settings",
        }
    }

    fn has_contents(self) -> bool {
        matches!(self, Self::Service(Service::Theme | Service::Settings))
    }

    /// The largest record that a read of this file may return.
    fn most(self) -> usize {
        if self.has_contents() {
            MAX_CONTENTS_RECORD_BYTES
        } else {
            MAX_RECORD_BYTES
        }
    }

    fn flags(self) -> u32 {
        match self {
            Self::Ack | Self::Submit => 1,
            Self::Transaction => 2,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Step {
    Idle,
    Walk,
    Open,
    Read,
    Write,
    Commit,
    /// Waiting for the receipt and for its acknowledgement to be accepted.
    Receipt,
    Clunk,
}

/// Three requests at most are outstanding: the event read, an acknowledgement
/// and one step of whatever file is being worked on. The root, `events`,
/// `ack`, `submit` and that file take five fids.
pub struct Session {
    wire: Option<Pipeline>,
    root: Fid,
    profile: Profile,
    epoch: u64,
    now: u64,
    /// Limits everything up to a finished negotiation.
    deadline: u64,
    error: Option<Error>,

    file: File,
    step: Step,
    tag: Option<Tag>,
    fid: Fid,
    iounit: u32,
    /// The bytes read so far, or the whole candidate being sent.
    buffer: Vec<u8>,
    written: usize,
    submission: u64,
    receipt: Option<u64>,
    /// The demand generation of the last candidate.
    answering: u64,
    due: Option<u64>,
    retry_at: Option<u64>,
    submit: Fid,

    events: Fid,
    events_iounit: u32,
    events_tag: Option<Tag>,
    offset: u64,
    journal: Vec<u8>,
    observed: u64,

    ack: Fid,
    ack_tag: Option<Tag>,
    ack_due: Option<u64>,
    acking: u64,
    acknowledged: u64,

    negotiated: bool,
    ready: bool,
    demand: Option<Demand>,
    interval_end: u64,
    outcome: Option<Outcome>,
    /// In the order of [`SERVICES`].
    progress: [Progress; 8],
    system: Option<System>,
    battery: Option<Battery>,
    volume: Option<Volume>,
    network: Option<Network>,
    session: Option<Choices<SessionFacts>>,
    power: Option<Choices<PowerFacts>>,
    /// Whole records that decoded, or empty before the first.
    theme: Vec<u8>,
    settings: Vec<u8>,
    revision: u16,
    /// What the candidate being sent is.
    sending: Sending,
    /// The submission of a reader's last action.
    action: u64,
    action_status: Option<ActionStatus>,
    perform: Option<Perform>,
    perform_power: Option<PerformPower>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Sending {
    Offer,
    Snapshot,
    Action,
    Answer,
}

const SERVICES: [Service; 8] = [
    Service::System,
    Service::Battery,
    Service::Volume,
    Service::Network,
    Service::Session,
    Service::Power,
    Service::Theme,
    Service::Settings,
];

impl Session {
    /// Takes over an authenticated connection whose only fid is `root`.
    /// Session fixed `profile` before launch: naming another one fails.
    /// `deadline` covers discovery and negotiation. Session itself allows ten
    /// seconds from launch.
    pub fn new(
        wire: Pipeline,
        root: Fid,
        profile: Profile,
        now: u64,
        deadline: u64,
    ) -> Result<Self, Error> {
        if deadline <= now {
            return Err(Error::Deadline);
        }
        let limits = wire.limits();
        if !wire.is_quiescent()
            || wire.fid_count() != 1
            || !wire.owns_fid(root)
            || limits.max_fids < 5
            || limits.max_outstanding < 3
            || !(512..=65536).contains(&wire.msize())
            || matches!(
                profile,
                Profile::Provider(Service::Session | Service::Theme | Service::Settings)
            )
        {
            return Err(Error::Invalid);
        }
        let mut session = Self {
            wire: Some(wire),
            root,
            profile,
            epoch: 0,
            now,
            deadline,
            error: None,
            file: File::Api,
            step: Step::Walk,
            tag: None,
            fid: Fid::NOFID,
            iounit: 0,
            buffer: Vec::with_capacity(MAX_RECORD_BYTES),
            written: 0,
            submission: 0,
            receipt: None,
            answering: 0,
            due: None,
            retry_at: None,
            submit: Fid::NOFID,
            events: Fid::NOFID,
            events_iounit: 0,
            events_tag: None,
            offset: 0,
            journal: Vec::with_capacity(MAX_RECORD_BYTES),
            observed: 0,
            ack: Fid::NOFID,
            ack_tag: None,
            ack_due: None,
            acking: 0,
            acknowledged: 0,
            negotiated: false,
            ready: false,
            demand: None,
            interval_end: 0,
            outcome: None,
            progress: Default::default(),
            system: None,
            battery: None,
            volume: None,
            network: None,
            session: None,
            power: None,
            theme: vec![],
            settings: vec![],
            revision: 0,
            sending: Sending::Offer,
            action: 0,
            action_status: None,
            perform: None,
            perform_power: None,
        };
        session.drive()?;
        Ok(session)
    }

    /// Negotiated, and still connected.
    pub fn ready(&self) -> bool {
        self.ready && self.error.is_none()
    }

    /// Why the session ended. Once set, nothing below reports a value.
    pub fn error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    /// Ends the session and closes the connection.
    pub fn close(&mut self) {
        self.fail(Error::Closed);
    }

    pub fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.wire.as_ref().map(AsFd::as_fd)
    }

    pub fn io_interest(&self) -> Result<IoInterest, Error> {
        Ok(self.wire.as_ref().ok_or(Error::Closed)?.io_interest()?)
    }

    /// When to call [`Self::dispatch`] even if the socket stays quiet.
    pub fn next_wake(&self) -> Option<u64> {
        if self.error.is_some() {
            return None;
        }
        let reads = self.progress.iter().filter(|service| service.behind());
        [self.expiry(), self.retry_at]
            .into_iter()
            .chain(reads.map(|service| service.retry_at))
            .flatten()
            .min()
    }

    /// A provider's newest demand. Sample only while it is active.
    pub fn demand(&self) -> Option<Demand> {
        self.demand.filter(|_| self.error.is_none())
    }

    /// The earliest time [`Self::publish`] can succeed, or `None` while there
    /// is no active demand or the last candidate is unfinished.
    pub fn publish_at(&self) -> Option<u64> {
        let active = self.demand.is_some_and(|demand| demand.active);
        (self.ready() && active && self.step == Step::Idle).then_some(self.interval_end)
    }

    /// What became of the last published candidate, once known.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// Sends one `system` candidate for the demand it was sampled under. Every
    /// error here leaves the session usable, unless [`Self::error`] is set.
    ///
    /// A candidate is never repeated. If the connection is lost, sign in
    /// again and sample afresh.
    pub fn publish(&mut self, demand: u64, state: State, now: u64) -> Result<(), Error> {
        self.offer(Service::System, demand, now, |epoch, submission| {
            encode_snapshot(epoch, submission, demand, state).map(Vec::from)
        })
    }

    /// As [`Self::publish`], for a provider of `battery`.
    pub fn publish_battery(
        &mut self,
        demand: u64,
        state: State<BatteryFacts>,
        now: u64,
    ) -> Result<(), Error> {
        self.offer(Service::Battery, demand, now, |epoch, submission| {
            encode_battery_snapshot(epoch, submission, demand, state).map(Vec::from)
        })
    }

    /// As [`Self::publish`], for a provider of `volume`. Its interval is
    /// shorter, so that a slider can follow.
    pub fn publish_volume(
        &mut self,
        demand: u64,
        state: &State<VolumeFacts>,
        now: u64,
    ) -> Result<(), Error> {
        self.offer(Service::Volume, demand, now, |epoch, submission| {
            encode_volume_snapshot(epoch, submission, demand, state).map(Vec::from)
        })
    }

    /// As [`Self::publish`], for a provider of `network`.
    pub fn publish_network(
        &mut self,
        demand: u64,
        state: State<NetworkFacts>,
        now: u64,
    ) -> Result<(), Error> {
        self.offer(Service::Network, demand, now, |epoch, submission| {
            encode_network_snapshot(epoch, submission, demand, state).map(Vec::from)
        })
    }

    /// As [`Self::publish`], for a provider of `power`. Claim an action only if
    /// the host would allow it now without a password.
    pub fn publish_power(
        &mut self,
        demand: u64,
        state: State<PowerFacts>,
        now: u64,
    ) -> Result<(), Error> {
        self.offer(Service::Power, demand, now, |epoch, submission| {
            encode_power_snapshot(epoch, submission, demand, state).map(Vec::from)
        })
    }

    /// The action a provider must perform and then [`Self::answer`]. Session
    /// waits two seconds for the answer. Check that the device still exists.
    pub fn perform(&self) -> Option<Perform> {
        self.perform.filter(|_| self.error.is_none())
    }

    /// The same for a provider of `power`.
    pub fn perform_power(&self) -> Option<PerformPower> {
        self.perform_power.filter(|_| self.error.is_none())
    }

    /// Reports how the action from [`Self::perform`] or [`Self::perform_power`] ended. On `Busy`, finish
    /// the current candidate first: do not perform the action again.
    pub fn answer(&mut self, id: u64, outcome: ActionOutcome, now: u64) -> Result<(), Error> {
        self.advance(now)?;
        let volume = self.perform.map(|perform| perform.id);
        let current = volume.or(self.perform_power.map(|perform| perform.id));
        if current != Some(id) {
            return Err(Error::Stale);
        }
        self.idle()?;
        let answer = encode_action_outcome(self.epoch, self.submission + 1, id, outcome)
            .map_err(|_| Error::Invalid)?;
        self.perform = None;
        self.perform_power = None;
        self.send(Sending::Answer, &answer)
    }

    /// Sends one action on `volume`. `target` is the target generation of the
    /// object that the user was looking at. [`Self::action_status`] follows it.
    ///
    /// An action is never repeated. If the connection is lost, show the state
    /// that the next one reports, and let the user decide.
    pub fn act(&mut self, target: u64, action: Action, now: u64) -> Result<(), Error> {
        self.start(3, now, |epoch, submission| {
            encode_volume_action(epoch, submission, target, action).map(Vec::from)
        })
    }

    /// Starts one action of `session`, as [`Self::act`] does for `volume`.
    /// Session asks the person before a log out, so do not ask as well. The
    /// result can take more than half a minute. One action of any service is
    /// outstanding on a connection.
    pub fn act_session(
        &mut self,
        target: u64,
        action: SessionAction,
        now: u64,
    ) -> Result<(), Error> {
        self.start(5, now, |epoch, submission| {
            encode_session_action(epoch, submission, target, action).map(Vec::from)
        })
    }

    /// The same for `power`. Session asks before both.
    pub fn act_power(&mut self, target: u64, action: PowerAction, now: u64) -> Result<(), Error> {
        self.start(5, now, |epoch, submission| {
            encode_power_action(epoch, submission, target, action).map(Vec::from)
        })
    }

    /// Sends an action that needs `revision`.
    fn start(
        &mut self,
        revision: u16,
        now: u64,
        encode: impl FnOnce(u64, u64) -> Result<Vec<u8>, Invalid>,
    ) -> Result<(), Error> {
        self.advance(now)?;
        if self.profile != Profile::Reader || (self.ready && self.revision < revision) {
            return Err(Error::Invalid);
        }
        if self.action_status == Some(ActionStatus::Pending) {
            return Err(Error::Busy);
        }
        self.idle()?;
        let bytes = encode(self.epoch, self.submission + 1).map_err(|_| Error::Invalid)?;
        self.action = self.submission + 1;
        self.action_status = Some(ActionStatus::Pending);
        self.send(Sending::Action, &bytes)
    }

    /// Where the last action stands. `None` before the first, and after the
    /// session ends, when an unfinished action has no known result.
    pub fn action_status(&self) -> Option<ActionStatus> {
        self.action_status.filter(|_| self.error.is_none())
    }

    fn idle(&self) -> Result<(), Error> {
        if self.ready && self.step == Step::Idle {
            Ok(())
        } else {
            Err(Error::Busy)
        }
    }

    fn send(&mut self, sending: Sending, candidate: &[u8]) -> Result<(), Error> {
        self.sending = sending;
        self.stage(candidate);
        self.drive().map_err(|error| self.fail(error))
    }

    fn offer(
        &mut self,
        service: Service,
        demand: u64,
        now: u64,
        encode: impl FnOnce(u64, u64) -> Result<Vec<u8>, Invalid>,
    ) -> Result<(), Error> {
        self.advance(now)?;
        if self.profile != Profile::Provider(service) {
            return Err(Error::Invalid);
        }
        self.idle()?;
        let current = Demand {
            generation: demand,
            active: true,
        };
        if self.demand != Some(current) {
            return Err(Error::Stale);
        }
        if now < self.interval_end {
            return Err(Error::Busy);
        }
        let candidate = encode(self.epoch, self.submission + 1).map_err(|_| Error::Invalid)?;
        self.outcome = None;
        self.answering = demand;
        self.send(Sending::Snapshot, &candidate)
    }

    /// A reader's current `system` value. `None` until the first one arrives, during a
    /// lock that hid it and after the session ends. Show nothing then, and
    /// show facts only for `State::Available`.
    pub fn system(&self) -> Option<System> {
        self.system.filter(|_| self.error.is_none())
    }

    /// The same for `battery`. Always `None` if Session selected revision 1.
    pub fn battery(&self) -> Option<Battery> {
        self.battery.filter(|_| self.error.is_none())
    }

    /// The same for `volume`. Always `None` before revision 3.
    pub fn volume(&self) -> Option<&Volume> {
        self.volume.as_ref().filter(|_| self.error.is_none())
    }

    /// The same for `network`. Always `None` before revision 4.
    pub fn network(&self) -> Option<Network> {
        self.network.filter(|_| self.error.is_none())
    }

    /// What `session` could start now. Always `None` before revision 5. Offer
    /// nothing without a value, and only what it says can start.
    pub fn session_choices(&self) -> Option<Choices<SessionFacts>> {
        self.session.filter(|_| self.error.is_none())
    }

    /// The same for `power`.
    pub fn power_choices(&self) -> Option<Choices<PowerFacts>> {
        self.power.filter(|_| self.error.is_none())
    }

    /// The newest whole version of the session's theme file. Always `None`
    /// before revision 6. A lock does not hide a value, and one stays while a
    /// newer one is read. A client that cannot use a version keeps the last one
    /// that it could use.
    pub fn theme(&self) -> Option<Object<Contents<'_>>> {
        self.contents(&self.theme, Service::Theme)
    }

    /// The same for the component's own settings file.
    pub fn settings(&self) -> Option<Object<Contents<'_>>> {
        self.contents(&self.settings, Service::Settings)
    }

    fn contents<'a>(&self, record: &'a [u8], service: Service) -> Option<Object<Contents<'a>>> {
        let (generation, state) = decode_contents(record, self.epoch, service).ok()?;
        self.error.is_none().then_some(Object { generation, state })
    }

    /// Does the I/O that is ready, within one byte budget and 32 replies. It
    /// never waits.
    pub fn dispatch(&mut self, now: u64, bytes: usize) -> Result<(), Error> {
        self.advance(now)?;
        self.exchange(bytes).map_err(|error| self.fail(error))
    }

    fn exchange(&mut self, bytes: usize) -> Result<(), Error> {
        self.drive()?;
        let mut budget = IoBudget::new(bytes);
        for _ in 0..32 {
            let wire = self.wire.as_mut().ok_or(Error::Closed)?;
            wire.poll_with_budget(&mut budget)?;
            let Some((tag, reply)) = wire.take_reply() else {
                break;
            };
            self.accept(tag, reply)?;
            self.drive()?;
            if budget.exhausted() {
                break;
            }
        }
        Ok(())
    }

    /// The first error wins, and closes the connection.
    fn fail(&mut self, error: Error) -> Error {
        self.wire = None;
        self.error.get_or_insert(error).clone()
    }

    fn expiry(&self) -> Option<u64> {
        let boot = (!self.ready).then_some(self.deadline);
        [boot, self.due, self.ack_due].into_iter().flatten().min()
    }

    fn advance(&mut self, now: u64) -> Result<(), Error> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        if now < self.now {
            return Err(Error::ClockRegression);
        }
        self.now = now;
        if self.expiry().is_some_and(|due| now >= due) {
            return Err(self.fail(Error::Deadline));
        }
        Ok(())
    }

    fn begin(&mut self, file: File) {
        self.file = file;
        self.step = Step::Walk;
        self.retry_at = None;
        self.due = self.ready.then(|| self.now.saturating_add(SILENCE_MS));
    }

    fn stage(&mut self, candidate: &[u8]) {
        self.buffer.clear();
        self.buffer.extend_from_slice(candidate);
        self.written = 0;
        self.submission += 1;
        self.receipt = None;
        self.begin(File::Transaction);
    }

    fn finish(&mut self) {
        self.step = Step::Idle;
        self.due = None;
    }

    /// Queues whatever the three requests can do next.
    fn drive(&mut self) -> Result<(), Error> {
        let wire = self.wire.as_mut().ok_or(Error::Closed)?;
        if self.ack != Fid::NOFID && self.ack_tag.is_none() && self.observed > self.acknowledged {
            let bytes = encode_ack(self.epoch, self.observed)?;
            self.ack_tag = Some(wire.write(self.ack, 0, &bytes)?);
            self.ack_due = Some(self.now.saturating_add(SILENCE_MS));
            self.acking = self.observed;
        }
        if self.events_iounit != 0 && self.events_tag.is_none() {
            let count = (MAX_RECORD_BYTES - self.journal.len()) as u32;
            let count = count.min(self.events_iounit);
            self.events_tag = Some(wire.read(self.events, self.offset, count)?);
        }
        if self.tag.is_some() {
            return Ok(());
        }
        if self.step == Step::Idle {
            let now = self.now;
            let next = self.progress.iter_mut().zip(SERVICES).find(|(service, _)| {
                service.behind() && service.retry_at.is_none_or(|at| now >= at)
            });
            let Some((progress, service)) = next else {
                return Ok(());
            };
            progress.expected = progress.announced;
            progress.retry_at = None;
            self.begin(File::Service(service));
        }
        let wire = self.wire.as_mut().ok_or(Error::Closed)?;
        self.tag = Some(match self.step {
            Step::Idle => return Ok(()),
            Step::Walk => {
                let (tag, fid) = wire.walk(self.root, &[self.file.name()])?;
                self.fid = fid;
                tag
            }
            Step::Open => wire.lopen(self.fid, self.file.flags())?,
            Step::Read => {
                // One byte past the limit shows a file that is too long.
                // Small enough for any pipeline that can read the other files.
                let left = self.file.most() + 1 - self.buffer.len();
                let count = left.min(MAX_RECORD_BYTES + 1) as u32;
                let offset = self.buffer.len() as u64;
                wire.read(self.fid, offset, count.min(self.iounit))?
            }
            Step::Write => {
                let rest = &self.buffer[self.written..];
                let part = &rest[..rest.len().min(self.iounit as usize)];
                wire.write(self.fid, self.written as u64, part)?
            }
            Step::Commit => {
                if self.retry_at.is_some_and(|at| self.now < at) {
                    return Ok(());
                }
                self.retry_at = None;
                let length = self.buffer.len() as u32;
                let control = encode_submit(self.epoch, self.submission, length)?;
                wire.write(self.submit, 0, &control)?
            }
            Step::Receipt => {
                // Session admits no other candidate before this.
                if !self.negotiated || self.receipt.is_none_or(|at| self.acknowledged < at) {
                    return Ok(());
                }
                self.step = Step::Clunk;
                wire.clunk(self.fid)?
            }
            Step::Clunk => wire.clunk(self.fid)?,
        });
        Ok(())
    }

    fn accept(&mut self, tag: Tag, reply: Reply) -> Result<(), Error> {
        if self.events_tag == Some(tag) {
            self.events_tag = None;
            match reply {
                Reply::Read(bytes) if !bytes.is_empty() => self.receive(&bytes),
                Reply::Error(errno) => Err(Error::Remote(errno.0)),
                _ => Err(Error::Protocol),
            }
        } else if self.ack_tag == Some(tag) {
            self.ack_tag = None;
            self.ack_due = None;
            match reply {
                Reply::Write(16) => {
                    self.acknowledged = self.acking;
                    Ok(())
                }
                Reply::Error(errno) => Err(Error::Remote(errno.0)),
                _ => Err(Error::Protocol),
            }
        } else if self.tag == Some(tag) {
            self.tag = None;
            self.progress(reply)
        } else {
            Err(Error::Protocol)
        }
    }

    /// Takes the reply to the current step of the current file.
    fn progress(&mut self, reply: Reply) -> Result<(), Error> {
        match (self.step, reply) {
            (Step::Walk, Reply::Walk(qids)) if qids.len() == 1 && qids[0].kind == QidKind::File => {
                self.step = Step::Open;
            }
            (Step::Open, Reply::Lopen { qid, iounit }) if qid.kind == QidKind::File => {
                self.opened(iounit)?;
            }
            (Step::Read, Reply::Read(bytes)) if bytes.is_empty() => {
                self.finish_read()?;
                self.step = Step::Clunk;
            }
            (Step::Read, Reply::Read(bytes)) => {
                self.buffer.extend_from_slice(&bytes);
                if self.buffer.len() > self.file.most() {
                    return Err(Error::Protocol);
                }
                // Contents take many replies, so each one has the time limit.
                if self.file.has_contents() {
                    self.due = Some(self.now.saturating_add(SILENCE_MS));
                }
            }
            (Step::Write, Reply::Write(count)) if count != 0 => {
                self.written += count as usize;
                if self.written == self.buffer.len() {
                    self.step = Step::Commit;
                }
            }
            (Step::Commit, Reply::Write(24)) => self.step = Step::Receipt,
            (Step::Commit, Reply::Error(errno))
                if self.receipt.is_none() && self.sending == Sending::Action =>
            {
                self.action_status = Some(match errno.0 {
                    EAGAIN => ActionStatus::Busy,
                    ESTALE => ActionStatus::Stale,
                    EACCES | EINVAL => ActionStatus::NotAllowed,
                    errno => return Err(Error::Remote(errno)),
                });
                self.step = Step::Clunk;
            }
            // Session stopped waiting for this answer and reported `unknown`.
            (Step::Commit, Reply::Error(errno))
                if self.receipt.is_none()
                    && self.sending == Sending::Answer
                    && errno.0 == ESTALE =>
            {
                self.step = Step::Clunk;
            }
            (Step::Commit, Reply::Error(errno))
                if self.receipt.is_none()
                    && matches!(self.sending, Sending::Offer | Sending::Snapshot) =>
            {
                match (self.ready, errno.0) {
                    (false, EAGAIN) => {
                        self.retry_at = Some(self.now.saturating_add(NEGOTIATE_RETRY_MS));
                    }
                    (true, EAGAIN) => {
                        self.outcome = Some(Outcome::TooSoon);
                        self.pause();
                        self.step = Step::Clunk;
                    }
                    (true, ESTALE) => {
                        self.outcome = Some(Outcome::Stale);
                        // Session already ended the demand this answered. The
                        // event that says so may still be on its way.
                        if let Some(demand) = &mut self.demand
                            && demand.generation == self.answering
                        {
                            demand.active = false;
                        }
                        self.step = Step::Clunk;
                    }
                    (_, errno) => return Err(Error::Remote(errno)),
                }
            }
            (Step::Open, Reply::Error(errno))
                if errno.0 == EAGAIN && matches!(self.file, File::Service(_)) =>
            {
                if let File::Service(service) = self.file {
                    match service {
                        Service::System => self.system = None,
                        Service::Battery => self.battery = None,
                        Service::Volume => self.volume = None,
                        Service::Network => self.network = None,
                        Service::Session => self.session = None,
                        Service::Power => self.power = None,
                        // The look that a client already has is not hidden.
                        Service::Theme | Service::Settings => {}
                    }
                    let progress = &mut self.progress[service as usize];
                    // One announced since then ends the wait at once.
                    if progress.announced == progress.expected {
                        progress.retry_at = Some(self.now.saturating_add(LOCKED_RETRY_MS));
                    }
                }
                self.step = Step::Clunk;
            }
            (Step::Clunk, Reply::Clunk) => match self.file {
                File::Api => self.begin(File::Limits),
                File::Limits => self.begin(File::Events),
                _ => {
                    self.ready = true;
                    self.finish();
                }
            },
            (_, Reply::Error(errno)) => return Err(Error::Remote(errno.0)),
            _ => return Err(Error::Protocol),
        }
        Ok(())
    }

    fn opened(&mut self, iounit: u32) -> Result<(), Error> {
        let msize = self.wire.as_ref().ok_or(Error::Closed)?.msize();
        // A write carries a longer header than a read's reply.
        let iounit = if iounit == 0 { msize } else { iounit }.min(msize - 23);
        match self.file {
            File::Events => {
                self.events = self.fid;
                self.events_iounit = iounit;
                self.begin(File::Ack);
            }
            File::Ack if iounit >= 16 => {
                self.ack = self.fid;
                self.begin(File::Submit);
            }
            File::Submit if iounit >= 24 => {
                self.submit = self.fid;
                let offer = encode_negotiate(self.epoch, self.submission + 1)?;
                self.stage(&offer);
            }
            File::Ack | File::Submit => return Err(Error::Protocol),
            File::Transaction => {
                self.iounit = iounit;
                self.step = Step::Write;
            }
            File::Api | File::Limits | File::Service(_) => {
                self.iounit = iounit;
                self.buffer.clear();
                self.step = Step::Read;
            }
        }
        Ok(())
    }

    fn finish_read(&mut self) -> Result<(), Error> {
        match self.file {
            File::Api => self.epoch = decode_api(&self.buffer, self.profile)?,
            File::Limits => {
                decode_limits(&self.buffer, self.epoch)?;
            }
            File::Service(service) => {
                let generation = match service {
                    Service::System => {
                        let (generation, state) = decode_system(&self.buffer, self.epoch)?;
                        self.system = Some(Object { generation, state });
                        generation
                    }
                    Service::Battery => {
                        let (generation, state) = decode_battery(&self.buffer, self.epoch)?;
                        self.battery = Some(Object { generation, state });
                        generation
                    }
                    Service::Volume => {
                        let volume = decode_volume(&self.buffer, self.epoch)?;
                        let generation = volume.generation;
                        self.volume = Some(volume);
                        generation
                    }
                    Service::Network => {
                        let (generation, state) = decode_network(&self.buffer, self.epoch)?;
                        self.network = Some(Object { generation, state });
                        generation
                    }
                    Service::Session => {
                        let choices = decode_session(&self.buffer, self.epoch)?;
                        self.session.insert(choices).generation
                    }
                    Service::Power => {
                        let choices = decode_power(&self.buffer, self.epoch)?;
                        self.power.insert(choices).generation
                    }
                    Service::Theme | Service::Settings => {
                        let (generation, _) = decode_contents(&self.buffer, self.epoch, service)?;
                        let record = if service == Service::Theme {
                            &mut self.theme
                        } else {
                            &mut self.settings
                        };
                        std::mem::swap(record, &mut self.buffer);
                        generation
                    }
                };
                // It may be newer than the announcement that prompted the read,
                // never older. One made since then prompts another read.
                let progress = &mut self.progress[service as usize];
                if generation < progress.expected {
                    return Err(Error::Protocol);
                }
                progress.fetched = generation;
            }
            _ => return Err(Error::Protocol),
        }
        Ok(())
    }

    fn receive(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.offset += bytes.len() as u64;
        self.journal.extend_from_slice(bytes);
        while let Some(length) = self.journal.first_chunk::<4>() {
            let length = u32::from_le_bytes(*length) as usize;
            if !(32..=MAX_RECORD_BYTES).contains(&length) {
                return Err(Error::Protocol);
            }
            if self.journal.len() < length {
                break;
            }
            let (sequence, event) = decode_event(&self.journal[..length], self.epoch)?;
            if sequence != self.observed + 1 {
                return Err(Error::Protocol);
            }
            self.observe(sequence, event)?;
            self.observed = sequence;
            self.journal.drain(..length);
        }
        Ok(())
    }

    fn observe(&mut self, sequence: u64, event: Event) -> Result<(), Error> {
        let provider = matches!(self.profile, Profile::Provider(_));
        match event {
            Event::Submitted {
                submission,
                candidate_kind,
            } if self.file == File::Transaction
                && matches!(self.step, Step::Commit | Step::Receipt)
                && self.receipt.is_none()
                && submission == self.submission
                && candidate_kind == u16::from_le_bytes([self.buffer[6], self.buffer[7]]) =>
            {
                self.receipt = Some(sequence);
                if self.sending == Sending::Snapshot {
                    self.outcome = Some(Outcome::Accepted);
                    self.pause();
                }
            }
            Event::Negotiated { profile, revision }
                if !self.negotiated && self.receipt.is_some() && profile == self.profile =>
            {
                self.negotiated = true;
                self.revision = revision;
            }
            Event::Refused if !self.negotiated && self.receipt.is_some() => {
                return Err(Error::Refused);
            }
            Event::Demand { generation, active }
                if self.negotiated
                    && provider
                    && self.demand.is_none_or(|old| old.generation < generation) =>
            {
                self.demand = Some(Demand { generation, active });
            }
            Event::ObjectPublished {
                service,
                generation,
                ..
            } if self.negotiated
                && !provider
                && generation > self.progress[service as usize].announced =>
            {
                let progress = &mut self.progress[service as usize];
                progress.announced = generation;
                progress.retry_at = None;
            }
            Event::ActionResult {
                submission,
                outcome,
            } if self.action_status == Some(ActionStatus::Pending)
                && submission == self.action
                && (self.submission > submission || self.receipt.is_some()) =>
            {
                self.action_status = Some(ActionStatus::Ended(outcome));
            }
            // Session has at most one outstanding. A new one means that it gave
            // up on the last.
            Event::Perform { id, action }
                if self.negotiated && self.profile == Profile::Provider(Service::Volume) =>
            {
                self.perform = Some(Perform { id, action });
            }
            Event::PerformPower { id, action }
                if self.negotiated && self.profile == Profile::Provider(Service::Power) =>
            {
                self.perform_power = Some(PerformPower { id, action });
            }
            _ => return Err(Error::Protocol),
        }
        Ok(())
    }

    /// Session's interval began before now. One more millisecond covers a
    /// caller's clock that rounds down.
    fn pause(&mut self) {
        let interval = match self.profile {
            Profile::Provider(Service::Volume) => VOLUME_INTERVAL_MS,
            _ => INTERVAL_MS,
        };
        self.interval_end = self.now.saturating_add(interval + 1);
    }
}
