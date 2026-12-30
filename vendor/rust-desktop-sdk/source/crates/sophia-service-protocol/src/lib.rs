//! Passive records for `sophia_service_fs_v1`, defined by
//! `spec/sophia-service-files-v1.kdl`. A decoded record grants nothing.
//!
//! Only what a client needs is here: it decodes objects and events, and
//! encodes candidates and controls.

/// The largest record the contract allows.
pub const MAX_RECORD_BYTES: usize = 1024;
/// The least time between two accepted candidates.
pub const INTERVAL_MS: u64 = 1000;
/// How long a value may go without a replacement before Session withdraws it.
pub const SILENCE_MS: u64 = 3000;

const HEADER: usize = 32;
const LIMITS: u64 = 1;
const SYSTEM: u64 = 2;
const NEGOTIATE: u64 = 256;
const SNAPSHOT: u64 = 257;

const CPU_BUSY: u64 = 1;
const LOGICAL_CPUS: u64 = 2;
const MEMORY: u64 = 4;
const SWAP: u64 = 8;

/// The bytes or values break the contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Invalid;

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid service record")
    }
}

impl std::error::Error for Invalid {}

fn check(valid: bool) -> Result<(), Invalid> {
    if valid { Ok(()) } else { Err(Invalid) }
}

fn get(bytes: &[u8], at: usize, width: usize) -> u64 {
    bytes[at..at + width]
        .iter()
        .rev()
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

fn put(bytes: &mut [u8], at: usize, width: usize, value: u64) {
    bytes[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Service {
    System,
}

/// What Session fixed for this connection before launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    /// Publishes facts for one service.
    Provider(Service),
    /// Reads the services it was granted.
    Reader,
}

/// An amount in use out of a total, in bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Usage {
    pub total_bytes: u64,
    pub used_bytes: u64,
}

/// `None` is a fact the provider could not measure. Never show it as zero.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SystemFacts {
    /// Time not idle across online logical processors, in thousandths.
    pub cpu_busy_permille: Option<u16>,
    pub logical_cpus: Option<u16>,
    pub memory: Option<Usage>,
    /// A total of zero means that the host has no swap.
    pub swap: Option<Usage>,
}

impl SystemFacts {
    fn check(&self) -> Result<(), Invalid> {
        check(
            *self != Self::default()
                && self.cpu_busy_permille.is_none_or(|busy| busy <= 1000)
                && self.logical_cpus != Some(0)
                && self.memory.is_none_or(|memory| memory.total_bytes != 0)
                && [self.memory, self.swap]
                    .into_iter()
                    .flatten()
                    .all(|usage| usage.used_bytes <= usage.total_bytes),
        )
    }
}

/// Only an available service has facts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Available(SystemFacts),
    /// No current facts. Some may arrive later.
    Waiting,
    /// The provider says this host cannot supply the service.
    Unsupported,
}

/// The two limits an owner may choose. The rest are fixed, and checked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub assembly_timeout_ms: u32,
    pub ack_progress_timeout_ms: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Negotiated(Profile),
    /// The owner supports none of the offered revisions.
    Refused,
    /// The owner took custody of a candidate.
    Submitted {
        submission: u64,
        candidate_kind: u16,
    },
    SystemPublished {
        generation: u64,
        qid_path: u64,
    },
    Demand {
        generation: u64,
        active: bool,
    },
}

/// Checks the whole `api` file against the expected profile and returns the
/// connection epoch.
pub fn decode_api(bytes: &[u8], profile: Profile) -> Result<u64, Invalid> {
    let prefix: &[u8] = match profile {
        Profile::Provider(_) => b"sophia-service-files version=1 role=provider epoch=",
        Profile::Reader => b"sophia-service-files version=1 role=reader epoch=",
    };
    let digits = bytes
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(b" fd_transfer=none\n"))
        .ok_or(Invalid)?;
    // A leading zero also covers the reserved epoch zero.
    check(digits.iter().all(u8::is_ascii_digit) && digits.first() != Some(&b'0'))?;
    std::str::from_utf8(digits)
        .ok()
        .and_then(|digits| digits.parse().ok())
        .ok_or(Invalid)
}

/// Checks the envelope and epoch. Returns the kind, sequence and body.
fn open(bytes: &[u8], epoch: u64) -> Result<(u64, u64, &[u8]), Invalid> {
    check(bytes.len() >= HEADER)?;
    let (kind, sequence) = (get(bytes, 6, 2), get(bytes, 24, 8));
    let body = match kind {
        16 | 17 => 8,
        18 | 32 => 16,
        19 => 24,
        LIMITS => 32,
        SYSTEM => 56,
        _ => return Err(Invalid),
    };
    check(
        bytes.len() == HEADER + body
            && get(bytes, 0, 4) == bytes.len() as u64
            && get(bytes, 4, 2) == 1
            && epoch != 0
            && get(bytes, 8, 8) == epoch
            && get(bytes, 16, 8) == 0
            // Objects carry no sequence, events always do.
            && (sequence != 0) == (kind >= 16),
    )?;
    Ok((kind, sequence, &bytes[HEADER..]))
}

pub fn decode_limits(bytes: &[u8], epoch: u64) -> Result<Limits, Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(
        kind == LIMITS
            && get(body, 0, 4) == 1
            && get(body, 4, 4) == 64
            && get(body, 8, 4) == 4096
            && get(body, 12, 4) == MAX_RECORD_BYTES as u64
            && (1..=12_000).contains(&get(body, 16, 4))
            && (1..=2000).contains(&get(body, 20, 4))
            && get(body, 24, 4) == INTERVAL_MS
            && get(body, 28, 4) == SILENCE_MS,
    )?;
    Ok(Limits {
        assembly_timeout_ms: get(body, 16, 4) as u32,
        ack_progress_timeout_ms: get(body, 20, 4) as u32,
    })
}

/// Returns the object's generation and state.
pub fn decode_system(bytes: &[u8], epoch: u64) -> Result<(u64, State), Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == SYSTEM)?;
    let (generation, present) = (get(body, 0, 8), get(body, 16, 4));
    check(generation != 0 && present <= 15 && get(body, 14, 2) == 0 && get(body, 20, 4) == 0)?;
    // A fact without its bit must be zero, so it cannot be shown by mistake.
    let fact = |bit, at, width| {
        let value = get(body, at, width);
        check(present & bit != 0 || value == 0)?;
        Ok((present & bit != 0).then_some(value))
    };
    let usage = |bit, at| {
        let (total, used) = (fact(bit, at, 8)?, fact(bit, at + 8, 8)?);
        Ok(total.zip(used).map(|(total_bytes, used_bytes)| Usage {
            total_bytes,
            used_bytes,
        }))
    };
    let facts = SystemFacts {
        cpu_busy_permille: fact(CPU_BUSY, 10, 2)?.map(|value| value as u16),
        logical_cpus: fact(LOGICAL_CPUS, 12, 2)?.map(|value| value as u16),
        memory: usage(MEMORY, 24)?,
        swap: usage(SWAP, 40)?,
    };
    let state = match (get(body, 8, 2), present) {
        (1, _) => {
            facts.check()?;
            State::Available(facts)
        }
        (2, 0) => State::Waiting,
        (3, 0) => State::Unsupported,
        _ => return Err(Invalid),
    };
    Ok((generation, state))
}

/// Returns the event's sequence and value.
pub fn decode_event(bytes: &[u8], epoch: u64) -> Result<(u64, Event), Invalid> {
    let (kind, sequence, body) = open(bytes, epoch)?;
    let event = match kind {
        16 => {
            check(get(body, 0, 2) == 1 && get(body, 6, 2) == 0)?;
            Event::Negotiated(match (get(body, 2, 2), get(body, 4, 2)) {
                (1, 1) => Profile::Provider(Service::System),
                (2, 0) => Profile::Reader,
                _ => return Err(Invalid),
            })
        }
        17 => {
            check(get(body, 0, 8) == 1)?;
            Event::Refused
        }
        18 => {
            let (submission, kind) = (get(body, 0, 8), get(body, 8, 8));
            check(submission != 0 && matches!(kind, NEGOTIATE | SNAPSHOT))?;
            Event::Submitted {
                submission,
                candidate_kind: kind as u16,
            }
        }
        19 => {
            let (generation, qid_path) = (get(body, 8, 8), get(body, 16, 8));
            check(get(body, 0, 8) == SYSTEM && generation != 0 && qid_path != 0)?;
            Event::SystemPublished {
                generation,
                qid_path,
            }
        }
        32 => {
            let (generation, active) = (get(body, 0, 8), get(body, 8, 8));
            check(generation != 0 && active <= 1)?;
            Event::Demand {
                generation,
                active: active == 1,
            }
        }
        _ => return Err(Invalid),
    };
    Ok((sequence, event))
}

fn candidate<const N: usize>(epoch: u64, submission: u64, kind: u64) -> Result<[u8; N], Invalid> {
    check(epoch != 0 && submission != 0)?;
    let mut bytes = [0; N];
    put(&mut bytes, 0, 4, N as u64);
    put(&mut bytes, 4, 2, 1);
    put(&mut bytes, 6, 2, kind);
    put(&mut bytes, 8, 8, epoch);
    put(&mut bytes, 16, 8, submission);
    Ok(bytes)
}

/// Offers revision 1, the only one there is.
pub fn encode_negotiate(epoch: u64, submission: u64) -> Result<[u8; 40], Invalid> {
    let mut bytes = candidate(epoch, submission, NEGOTIATE)?;
    put(&mut bytes, HEADER, 2, 1);
    put(&mut bytes, HEADER + 2, 2, 1);
    Ok(bytes)
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: State,
) -> Result<[u8; 88], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    let facts = match state {
        State::Available(facts) => facts,
        State::Waiting => {
            put(body, 8, 2, 2);
            return Ok(bytes);
        }
        State::Unsupported => {
            put(body, 8, 2, 3);
            return Ok(bytes);
        }
    };
    facts.check()?;
    put(body, 8, 2, 1);
    let mut present = 0;
    if let Some(busy) = facts.cpu_busy_permille {
        present |= CPU_BUSY;
        put(body, 10, 2, busy.into());
    }
    if let Some(count) = facts.logical_cpus {
        present |= LOGICAL_CPUS;
        put(body, 12, 2, count.into());
    }
    for (bit, at, usage) in [(MEMORY, 24, facts.memory), (SWAP, 40, facts.swap)] {
        if let Some(usage) = usage {
            present |= bit;
            put(body, at, 8, usage.total_bytes);
            put(body, at + 8, 8, usage.used_bytes);
        }
    }
    put(body, 16, 4, present);
    Ok(bytes)
}

/// The control that transfers custody of one assembled candidate.
pub fn encode_submit(epoch: u64, submission: u64, length: u32) -> Result<[u8; 24], Invalid> {
    check(epoch != 0 && submission != 0 && (40..=MAX_RECORD_BYTES as u32).contains(&length))?;
    let mut bytes = [0; 24];
    put(&mut bytes, 0, 8, epoch);
    put(&mut bytes, 8, 8, submission);
    put(&mut bytes, 16, 4, length.into());
    Ok(bytes)
}

/// Acknowledges every event up to and including `sequence`.
pub fn encode_ack(epoch: u64, sequence: u64) -> Result<[u8; 16], Invalid> {
    check(epoch != 0 && sequence != 0)?;
    let mut bytes = [0; 16];
    put(&mut bytes, 0, 8, epoch);
    put(&mut bytes, 8, 8, sequence);
    Ok(bytes)
}
