//! The `network` service of revision 4.
use crate::{
    HEADER, Invalid, NETWORK, NETWORK_SNAPSHOT, State, candidate, check, fact, get, open, put,
    put_state,
};

const RECEIVED: u64 = 1;
const SENT: u64 = 2;
pub(crate) const BODY: usize = 40;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Connection {
    /// No running interface has a default route.
    Disconnected = 1,
    Wired = 2,
    Wifi = 3,
    /// Connected, by a kind that the provider could not establish.
    Other = 4,
}

/// The host's main connection. It does not prove that the internet is
/// reachable. `None` is a speed that is not known yet. Never show it as zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NetworkFacts {
    pub connection: Connection,
    pub received_bytes_per_second: Option<u64>,
    pub sent_bytes_per_second: Option<u64>,
}

impl NetworkFacts {
    fn check(&self) -> Result<(), Invalid> {
        let speeds = (self.received_bytes_per_second, self.sent_bytes_per_second);
        check(self.connection != Connection::Disconnected || speeds == (None, None))
    }
}

/// Returns the object's generation and state.
pub fn decode_network(bytes: &[u8], epoch: u64) -> Result<(u64, State<NetworkFacts>), Invalid> {
    let (kind, _, body) = open(bytes, epoch)?;
    check(kind == NETWORK)?;
    let (generation, present) = (get(body, 0, 8), get(body, 16, 4));
    check(generation != 0 && present <= 3 && get(body, 12, 4) == 0 && get(body, 20, 4) == 0)?;
    let received_bytes_per_second = fact(body, RECEIVED, 24, 8)?;
    let sent_bytes_per_second = fact(body, SENT, 32, 8)?;
    let connection = match (get(body, 8, 2), get(body, 10, 2)) {
        (1, 1) => Connection::Disconnected,
        (1, 2) => Connection::Wired,
        (1, 3) => Connection::Wifi,
        (1, 4) => Connection::Other,
        (2, 0) if present == 0 => return Ok((generation, State::Waiting)),
        (3, 0) if present == 0 => return Ok((generation, State::Unsupported)),
        _ => return Err(Invalid),
    };
    let facts = NetworkFacts {
        connection,
        received_bytes_per_second,
        sent_bytes_per_second,
    };
    facts.check()?;
    Ok((generation, State::Available(facts)))
}

/// `demand` is the generation of the active demand that `state` answers.
pub fn encode_network_snapshot(
    epoch: u64,
    submission: u64,
    demand: u64,
    state: State<NetworkFacts>,
) -> Result<[u8; HEADER + BODY], Invalid> {
    check(demand != 0)?;
    let mut bytes = candidate(epoch, submission, NETWORK_SNAPSHOT)?;
    let body = &mut bytes[HEADER..];
    put(body, 0, 8, demand);
    let Some(facts) = put_state(body, state) else {
        return Ok(bytes);
    };
    facts.check()?;
    put(body, 10, 2, facts.connection as u64);
    let mut present = 0;
    for (bit, at, speed) in [
        (RECEIVED, 24, facts.received_bytes_per_second),
        (SENT, 32, facts.sent_bytes_per_second),
    ] {
        if let Some(speed) = speed {
            present |= bit;
            put(body, at, 8, speed);
        }
    }
    put(body, 16, 4, present);
    Ok(bytes)
}
