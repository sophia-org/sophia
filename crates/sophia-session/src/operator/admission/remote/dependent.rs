//! A single protected launch can receive the stream instead of the human.
//! Both principals sign the same pair of statements in different domains.
use super::*;

pub(super) struct Dependent {
    pub statement: Statement,
    pub peer: Peer,
    pub expires: Instant,
}

impl Dependent {
    pub fn review(
        seat: &AuthenticatedSeat,
        principal: Principal,
        worker: WorkerAuthority,
        human: &Statement,
        lines: &mut Vec<String>,
    ) -> io::Result<Self> {
        let Principal::ConfinedAgent(id) = principal else {
            return Err(denied());
        };
        let channel = seat.launch_channel(&worker)?;
        let peer = seat.protected_peer(worker)?;
        let record = seat.record(principal).ok_or_else(denied)?;
        let policy = &record.policy;
        let access = policy.desktop_access.ok_or_else(denied)?;
        let ceiling = human.policy.desktop_access.ok_or_else(denied)?;
        if channel.source() != record.source
            || !policy.eligible(Desktop::Disposable)
            || policy.commands.generation != human.policy.commands.generation
            || access == DesktopAccess::LaunchWitness
            || (access.input() && !ceiling.input())
            || (access.frames() && !ceiling.frames())
            || Instant::now() >= record.expires
            || remaining(policy.expires_unix).is_err()
        {
            return Err(denied());
        }
        let Channel::Launch {
            principal: app,
            namespace,
            launch,
            audience,
        } = channel
        else {
            return Err(denied());
        };
        lines.extend([
            format!("Only agent {id} receives access  |  Human must sign and stay connected"),
            format!(
                "Agent key  |  {}",
                sophia_factotum::operator::fingerprint(policy.key)
            ),
            format!(
                "Credential {}  |  Expires at Unix time {}",
                record.generation, policy.expires_unix
            ),
            format!("App {app}  |  Namespace {namespace}"),
            format!("Launch {launch}  |  Audience {audience}"),
            format!("Agent  |  {}", scope(policy)?),
        ]);
        Ok(Self {
            statement: Statement {
                policy: policy.clone(),
                credential: record.generation,
                channel,
                purpose: Purpose::Admit,
                ..human.clone()
            },
            peer,
            expires: record.expires,
        })
    }

    pub fn bind(&mut self, human: &Statement, now: Instant) -> io::Result<Instant> {
        self.statement.lock_epoch = human.lock_epoch;
        self.statement.attempt = human.attempt;
        self.statement.lease_ms = human.lease_ms;
        Ok(self
            .expires
            .min(now + remaining(self.statement.policy.expires_unix)?))
    }

    pub fn live(&self, ingress: &Ingress) -> bool {
        self.peer.live(ingress) && remaining(self.statement.policy.expires_unix).is_ok()
    }
}

pub(super) fn scope(policy: &Policy) -> io::Result<&'static str> {
    match policy.desktop_access {
        Some(DesktopAccess::Frames) => Ok("Frames only"),
        Some(DesktopAccess::Input) => Ok("Account input only"),
        Some(DesktopAccess::InputAndFrames) => Ok("Account input and frames"),
        _ => Err(denied()),
    }
}
