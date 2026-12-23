//! A protected signer and a confined client reconstruct the same request.
//! Only the launcher chooses the signer's pins, purpose and access.
use super::*;
use registered::Selection;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Intent {
    pub selection: Selection,
    pub resume: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fresh {
    seat: [u8; 32],
    session: u64,
    catalog: u64,
    attempt: u64,
    epoch: u64,
    launch: u64,
    ssh: Vec<u8>,
}

pub(crate) struct Pair {
    pub human: Option<Statement>,
    pub agent: Statement,
}

impl Pair {
    pub fn digest(&self) -> io::Result<[u8; 32]> {
        match &self.human {
            None => self.agent.binding(),
            Some(h) => binding(h, Some(&self.agent), Signer::Agent),
        }
    }
}

impl Intent {
    /// Convert the owner's challenge to the only facts the signer accepts.
    pub fn facts(&self, human: Option<&Statement>, agent: &Statement) -> io::Result<Fresh> {
        let Channel::Launch { launch, .. } = agent.channel else {
            return Err(denied());
        };
        let ssh = match human.map(|h| &h.channel) {
            None => vec![],
            Some(Channel::Ssh { session_id, .. }) => session_id.clone(),
            _ => return Err(denied()),
        };
        let fresh = Fresh {
            seat: agent.seat,
            session: agent.session,
            catalog: agent.policy.commands.generation,
            attempt: agent.attempt,
            epoch: agent.lock_epoch,
            launch,
            ssh,
        };
        let pair = self.rebuild(&fresh)?;
        if pair.human.as_ref() != human || pair.agent != *agent {
            return Err(denied());
        }
        Ok(fresh)
    }

    pub fn rebuild(&self, f: &Fresh) -> io::Result<Pair> {
        let s = self.selection;
        s.validate()?;
        let a = s.agent.ok_or_else(denied)?;
        if f.seat == [0; 32] || f.session == 0 || f.catalog == 0 || f.launch == 0 {
            return Err(denied());
        }
        let purpose = if self.resume {
            if f.attempt <= 2 || f.epoch == 0 || !Channel::valid_ssh_id(&f.ssh) {
                return Err(denied());
            }
            Purpose::Admit
        } else {
            if f.attempt != 2 || f.epoch != 0 || !f.ssh.is_empty() {
                return Err(denied());
            }
            Purpose::Enroll
        };
        let policy = s.policy(f.catalog);
        let agent = Statement {
            purpose,
            seat: f.seat,
            session: f.session,
            attempt: f.attempt,
            credential: 2,
            lock_epoch: f.epoch,
            desktop: Desktop::RemoteOnly,
            policy: a.policy(&policy),
            channel: a.channel(f.launch),
            lease_ms: if self.resume { s.lease_ms.get() } else { 0 },
            window: None,
        };
        let human = self.resume.then(|| Statement {
            credential: 1,
            policy,
            channel: Channel::Ssh {
                host_key_sha256: s.host_key_sha256,
                session_id: f.ssh.clone(),
            },
            ..agent.clone()
        });
        Ok(Pair { human, agent })
    }
}
