//! Personal command and inspection decisions in the protected owner process.
//! The private console carries a question, never the intent used to answer it.
use super::*;
use rustix::net::{SendFlags, send};
use std::io::Read;

const START: &[u8; 8] = b"SOPHOW01";

#[derive(Clone, Copy)]
pub struct OwnerStartup {
    pub seat: [u8; 32],
    pub session: u64,
    pub last_attempt: u64,
}

impl AuthenticatedSeat {
    pub(super) fn announce_owner_startup(&self) -> io::Result<()> {
        let console = self.console.as_ref().ok_or_else(denied)?;
        let mut bytes = [0; 56];
        bytes[..8].copy_from_slice(START);
        bytes[8..40].copy_from_slice(&self.seat);
        bytes[40..48].copy_from_slice(&self.session.to_le_bytes());
        bytes[48..].copy_from_slice(&self.last.to_le_bytes());
        if !console.available()
            || send(
                &console.channel,
                &bytes,
                SendFlags::DONTWAIT | SendFlags::NOSIGNAL,
            )? != bytes.len()
        {
            return Err(denied());
        }
        Ok(())
    }
}

/// Keep this endpoint in the process that created the pair. Dropping it
/// ends review or active access. No reconnect or replacement on failure.
pub struct OwnerPresenter {
    pub(super) selected: Vec<AssistantSelection>,
    channel: Option<UnixStream>,
    startup: Option<OwnerStartup>,
    epoch: u64,
}

impl OwnerPresenter {
    /// Pass only the returned Session end to the protected launcher.
    pub fn pair() -> io::Result<(Self, UnixStream)> {
        let (channel, session) = UnixStream::pair()?;
        Ok((
            Self {
                channel: Some(channel),
                startup: None,
                selected: Vec::new(),
                epoch: 0,
            },
            session,
        ))
    }

    /// Pin the fresh Session and the restored attempt floor exactly once.
    pub fn startup(&mut self, deadline: Instant) -> io::Result<OwnerStartup> {
        let mut channel = self.channel.take().ok_or_else(denied)?;
        if self.startup.is_some() {
            return Err(denied());
        }
        let mut bytes = [0; 56];
        let mut used = 0;
        while used < bytes.len() {
            used += read_before(&mut channel, &mut bytes[used..], deadline)?;
        }
        if &bytes[..8] != START || Instant::now() >= deadline {
            return Err(denied());
        }
        let startup = OwnerStartup {
            seat: bytes[8..40].try_into().map_err(|_| denied())?,
            session: u64::from_le_bytes(bytes[40..48].try_into().map_err(|_| denied())?),
            last_attempt: u64::from_le_bytes(bytes[48..].try_into().map_err(|_| denied())?),
        };
        if startup.session == 0 || startup.seat == [0; 32] || startup.last_attempt == u64::MAX {
            return Err(denied());
        }
        self.startup = Some(startup);
        self.channel = Some(channel);
        Ok(startup)
    }

    /// Wait off the Session loop with a future deadline. An idle timeout
    /// before the first byte leaves the console available. Passing an
    /// elapsed deadline or timing out mid-question ends the console.
    pub fn review(&mut self, deadline: Instant) -> io::Result<Option<OwnerReview<'_>>> {
        self.review_until(deadline, None)
    }

    pub(super) fn review_until<'a>(
        &'a mut self,
        deadline: Instant,
        next_button: Option<&'a OwnedFd>,
    ) -> io::Result<Option<OwnerReview<'a>>> {
        let mut channel = self.channel.take().ok_or_else(denied)?;
        let start = self.startup.ok_or_else(denied)?;
        let Some(question) = Question::read(&mut channel, deadline, next_button)? else {
            self.channel = Some(channel);
            return Ok(None);
        };
        let facts = &question.facts;
        let attempt = facts["attempt"].as_u64().ok_or_else(denied)?;
        let epoch = facts["epoch"].as_u64().ok_or_else(denied)?;
        let source = &facts["source"];
        let launch = match (source.get("launch"), source.get("ssh_host_sha256")) {
            (Some(id), None) => Some(id.as_u64().and_then(NonZeroU64::new).ok_or_else(denied)?),
            (None, Some(_)) => None,
            _ => return Err(denied()),
        };
        let principal = &facts["principal"];
        let id = |v: &serde_json::Value| v.as_u64().and_then(NonZeroU64::new).ok_or_else(denied);
        let principal = match (principal.get("agent"), principal.get("device")) {
            (Some(n), None) => Principal::ConfinedAgent(id(n)?),
            (None, Some(n)) => Principal::HumanDevice(id(n)?),
            _ => return Err(denied()),
        };
        let purpose = match facts["stage"].as_str() {
            Some("enroll") => Purpose::Enroll,
            Some("admit") => Purpose::Admit,
            _ => return Err(denied()),
        };
        if facts["session"] != start.session
            || facts["desktop"] != "Personal"
            || attempt <= start.last_attempt
            || epoch < self.epoch
        {
            return Err(denied());
        }
        let asks_each_time = match facts["consent"].as_str() {
            Some("AskEveryTime") => true,
            Some("AlwaysAllowWhileUnlocked") => false,
            _ => return Err(denied()),
        };
        Ok(Some(OwnerReview {
            presenter: self,
            next_button,
            principal,
            purpose,
            channel,
            question,
            attempt,
            epoch,
            launch,
            asks_each_time,
            deadline: deadline.min(Instant::now() + Duration::from_millis(CHALLENGE_MSEC)),
        }))
    }
}

/// Answer once. Dropping an unanswered review ends the console.
pub struct OwnerReview<'a> {
    presenter: &'a mut OwnerPresenter,
    next_button: Option<&'a OwnedFd>,
    principal: Principal,
    purpose: Purpose,
    channel: UnixStream,
    question: Question,
    attempt: u64,
    epoch: u64,
    launch: Option<NonZeroU64>,
    asks_each_time: bool,
    deadline: Instant,
}

impl OwnerReview<'_> {
    /// Routing hints only. The full statement must still match independent intent.
    pub fn request(&self) -> (Purpose, Principal) {
        (self.purpose, self.principal)
    }

    pub fn attempt(&self) -> u64 {
        self.attempt
    }

    pub fn lock_epoch(&self) -> u64 {
        self.epoch
    }

    /// Session assigns this number. The owner still supplies the approved
    /// principal, namespace and audience from the protected registration.
    pub fn launch_generation(&self) -> Option<NonZeroU64> {
        self.launch
    }

    /// Allows the caller to notice withdrawal. Never infer approval here.
    pub fn asks_each_time(&self) -> bool {
        self.asks_each_time
    }

    fn finish(self) -> io::Result<()> {
        self.presenter
            .startup
            .as_mut()
            .ok_or_else(denied)?
            .last_attempt = self.attempt;
        self.presenter.epoch = self.epoch;
        self.presenter.channel = Some(self.channel);
        Ok(())
    }

    pub fn decline(self) -> io::Result<()> {
        self.question.answer(&self.channel, b'D', self.deadline)?;
        self.finish()
    }

    /// Send E only for an exact selection. D spends the attempt but keeps
    /// selections available. E consumes the selection even if Session
    /// never saves it, for example if the local gesture times out.
    pub fn enroll_assistant(self) -> io::Result<Option<Statement>> {
        Ok(self.offer_assistant()?.map(|(statement, _)| statement))
    }

    pub(super) fn offer_assistant(self) -> io::Result<Option<(Statement, AssistantSelection)>> {
        if self.purpose == Purpose::Enroll
            && let Some(index) = self
                .presenter
                .selected
                .iter()
                .position(|s| s.principal() == self.principal)
            && let Ok(expected) = self.enrollment(|catalog, inspection| {
                self.presenter.selected[index].resolve(catalog, inspection)
            })
            && let Ok(reply) = self.approval(&expected, Decision::ConfirmEnrollment)
        {
            let selection = self.presenter.selected.swap_remove(index);
            self.respond(&expected, reply)?;
            return Ok(Some((expected, selection)));
        }
        self.decline()?;
        Ok(None)
    }

    /// Only for a deliberate re-review against a protected earlier policy.
    /// Never reconstruct rights or consent from the incoming question.
    pub fn reapprove_catalog(
        self,
        prior: &Policy,
        source: EnrollmentSource,
    ) -> io::Result<Option<Statement>> {
        if self.purpose == Purpose::Enroll
            && let Ok(expected) = self.enrollment(|catalog, inspection| {
                Ok((prior.refreshed(catalog, inspection)?, source))
            })
            && let Ok(reply) = self.approval(&expected, Decision::ConfirmEnrollment)
        {
            self.respond(&expected, reply)?;
            return Ok(Some(expected));
        }
        self.decline()?;
        Ok(None)
    }

    fn enrollment(
        &self,
        resolve: impl FnOnce(u64, Option<NonZeroU64>) -> io::Result<(Policy, EnrollmentSource)>,
    ) -> io::Result<Statement> {
        let facts = &self.question.facts;
        let catalog = facts["catalog"].as_u64().ok_or_else(denied)?;
        let inspection = match facts.get("inspection") {
            Some(serde_json::Value::Null) => None,
            Some(n) => Some(n.as_u64().and_then(NonZeroU64::new).ok_or_else(denied)?),
            None => return Err(denied()),
        };
        let (policy, source) = resolve(catalog, inspection)?;
        let EnrollmentSource::Launch {
            principal,
            namespace,
            audience,
        } = source
        else {
            return Err(denied());
        };
        self.assistant_request(
            Purpose::Enroll,
            policy,
            self.attempt,
            Channel::Launch {
                principal,
                namespace,
                audience,
                launch: self.launch.ok_or_else(denied)?.get(),
            },
            0,
        )
    }

    /// Use the approved launch and credential, never the question's rights.
    /// After restore pin the first launch generation for this Session.
    /// Standing consent still needs an explicit invocation by the caller.
    pub fn admit_assistant(
        self,
        policy: Policy,
        credential: u64,
        channel: Channel,
        lease_ms: u64,
        decision: Decision,
    ) -> io::Result<Option<Statement>> {
        if let Ok(expected) =
            self.assistant_request(Purpose::Admit, policy, credential, channel, lease_ms)
            && let Ok(reply) = self.approval(&expected, decision)
        {
            return Ok(self.respond(&expected, reply)?.then_some(expected));
        }
        self.decline()?;
        Ok(None)
    }

    fn assistant_request(
        &self,
        purpose: Purpose,
        policy: Policy,
        credential: u64,
        channel: Channel,
        lease_ms: u64,
    ) -> io::Result<Statement> {
        if self.purpose != purpose
            || !policy.offered_by_login()
            || !matches!(channel, Channel::Launch { .. })
        {
            return Err(denied());
        }
        let window = if purpose == Purpose::Admit && policy.demo().is_some() {
            Some(WindowInput::reviewed(&self.question.facts["demo_steps"]).ok_or_else(denied)?)
        } else {
            None
        };
        let startup = self.presenter.startup.ok_or_else(denied)?;
        Ok(Statement {
            purpose,
            seat: startup.seat,
            session: startup.session,
            attempt: self.attempt,
            credential,
            lock_epoch: self.epoch,
            desktop: Desktop::Personal,
            policy,
            window,
            lease_ms,
            channel,
        })
    }

    fn approval(&self, expected: &Statement, decision: Decision) -> io::Result<(u8, Instant)> {
        let lifetime =
            remaining(expected.policy.expires_unix)?.min(Duration::from_millis(CHALLENGE_MSEC));
        let deadline = self.deadline.min(Instant::now() + lifetime);
        let startup = self.presenter.startup.ok_or_else(denied)?;
        if !expected.valid_personal_request()
            || startup.seat != expected.seat
            || startup.session != expected.session
            || self.question.bytes != owner::frame(expected, false, self.question.receipt)?
        {
            return Err(denied());
        }
        let answer = match (expected.purpose, decision) {
            (Purpose::Enroll, Decision::ConfirmEnrollment) => b'E',
            (Purpose::Admit, Decision::ApproveOnce) => b'A',
            (Purpose::Admit, Decision::InvokeStandingAssistant)
                if expected.policy.consent == AssistantConsent::AlwaysAllowWhileUnlocked =>
            {
                b'S'
            }
            _ => return Err(denied()),
        };
        Ok((answer, deadline))
    }

    /// Supply independently authorized intent and trusted launch facts.
    /// Success means replies sent. Only Session can confirm a grant or save.
    pub fn confirm(self, expected: &Statement, decision: Decision) -> io::Result<()> {
        let reply = self.approval(expected, decision)?;
        self.respond(expected, reply)?
            .then_some(())
            .ok_or_else(denied)
    }

    fn respond(
        mut self,
        expected: &Statement,
        (answer, deadline): (u8, Instant),
    ) -> io::Result<bool> {
        self.question.answer(&self.channel, answer, deadline)?;
        if expected.purpose == Purpose::Admit {
            let Some(active) = Question::read(&mut self.channel, deadline, self.next_button)?
            else {
                self.next_button.ok_or_else(denied)?;
                self.finish()?;
                return Ok(false);
            };
            if active.receipt == self.question.receipt
                || active.bytes != owner::frame(expected, true, active.receipt)?
            {
                return Err(denied());
            }
            remaining(expected.policy.expires_unix)?;
            active.answer(&self.channel, b'V', deadline)?;
        }
        self.finish()?;
        Ok(true)
    }
}

pub(super) fn read_before(
    channel: &mut UnixStream,
    bytes: &mut [u8],
    deadline: Instant,
) -> io::Result<usize> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() || bytes.is_empty() {
        return Err(denied());
    }
    channel.set_read_timeout(Some(left))?;
    let n = channel.read(bytes)?;
    if n == 0 {
        return Err(denied());
    }
    Ok(n)
}

struct Question {
    bytes: Vec<u8>,
    facts: serde_json::Value,
    receipt: [u8; 16],
}

impl Question {
    fn read(
        channel: &mut UnixStream,
        deadline: Instant,
        next_button: Option<&OwnedFd>,
    ) -> io::Result<Option<Self>> {
        // Session can request again only after cancellation. Leave the new
        // hold queued for the manager and never interrupt a partial frame.
        if let Some(next) = next_button {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};
            let mut fds = [
                PollFd::new(&*channel, PollFlags::IN),
                PollFd::new(next, PollFlags::IN),
            ];
            loop {
                let left = Timespec::try_from(deadline.saturating_duration_since(Instant::now()))
                    .map_err(|_| denied())?;
                match poll(&mut fds, Some(&left)) {
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(e) => return Err(e.into()),
                    Ok(_) if !(fds[1].revents() - PollFlags::IN).is_empty() => return Err(denied()),
                    Ok(_) if fds[0].revents().is_empty() => return Ok(None),
                    Ok(_) => break,
                }
            }
        }
        let mut bytes = vec![0; owner::MAX_FRAME];
        let mut used = 0;
        loop {
            let n = match read_before(channel, &mut bytes[used..], deadline) {
                Err(e)
                    if used == 0
                        && matches!(
                            e.kind(),
                            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                        ) =>
                {
                    return Ok(None);
                }
                other => other?,
            };
            let complete = bytes[used..used + n].contains(&b'\n');
            used += n;
            if complete {
                break;
            }
        }
        bytes.truncate(used);
        let mut facts: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| denied())?;
        facts.sort_all_objects();
        // Reject duplicate keys and alternate spellings before exposing facts.
        if bytes.strip_suffix(b"\n") != Some(serde_json::to_vec(&facts)?.as_slice())
            || Instant::now() >= deadline
            || !owner::quiet(channel)
        {
            return Err(denied());
        }
        let receipt = serde_json::from_value(facts.get_mut("receipt").ok_or_else(denied)?.take())
            .map_err(|_| denied())?;
        Ok(Some(Self {
            bytes,
            facts,
            receipt,
        }))
    }

    fn answer(&self, channel: &UnixStream, answer: u8, deadline: Instant) -> io::Result<()> {
        let mut reply = [answer; 17];
        reply[1..].copy_from_slice(&self.receipt);
        if Instant::now() >= deadline
            || !owner::quiet(channel)
            || send(channel, &reply, SendFlags::DONTWAIT | SendFlags::NOSIGNAL)? != reply.len()
        {
            return Err(denied());
        }
        Ok(())
    }
}
