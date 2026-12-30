//! The `network` service of revision 4: the host's main connection and how
//! fast data moves over it. No value here names an interface or an address.
use super::{ServiceState, get, get_fact, invalid, put, put_state, require};
use crate::BinaryCodecError;

const RECEIVED: u64 = 1;
const SENT: u64 = 1 << 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum NetworkConnection {
    /// No running interface has a default route.
    Disconnected = 1,
    Wired = 2,
    Wifi = 3,
    /// Connected, by a kind that the provider could not establish.
    Other = 4,
}

/// The main connection. `None` is a speed that is not known yet, never zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NetworkFacts {
    pub connection: NetworkConnection,
    pub received_bytes_per_second: Option<u64>,
    pub sent_bytes_per_second: Option<u64>,
}

impl NetworkFacts {
    fn validate(self) -> Result<(), BinaryCodecError> {
        require(
            self.connection != NetworkConnection::Disconnected
                || (self.received_bytes_per_second.is_none()
                    && self.sent_bytes_per_second.is_none()),
        )
    }
}

pub(super) fn put_network(
    body: &mut [u8],
    state: ServiceState<NetworkFacts>,
) -> Result<(), BinaryCodecError> {
    let Some(facts) = put_state(body, state) else {
        return Ok(());
    };
    facts.validate()?;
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
    Ok(())
}

pub(super) fn get_network(body: &[u8]) -> Result<ServiceState<NetworkFacts>, BinaryCodecError> {
    let present = get(body, 16, 4);
    require(present <= (RECEIVED | SENT) && get(body, 12, 4) == 0 && get(body, 20, 4) == 0)?;
    let received = get_fact(body, RECEIVED, 24, 8)?;
    let sent = get_fact(body, SENT, 32, 8)?;
    let connection = match (get(body, 8, 2), get(body, 10, 2)) {
        (1, 1) => NetworkConnection::Disconnected,
        (1, 2) => NetworkConnection::Wired,
        (1, 3) => NetworkConnection::Wifi,
        (1, 4) => NetworkConnection::Other,
        (2, 0) if present == 0 => return Ok(ServiceState::Waiting),
        (3, 0) if present == 0 => return Ok(ServiceState::Unsupported),
        _ => return Err(invalid()),
    };
    let facts = NetworkFacts {
        connection,
        received_bytes_per_second: (present & RECEIVED != 0).then_some(received),
        sent_bytes_per_second: (present & SENT != 0).then_some(sent),
    };
    facts.validate()?;
    Ok(ServiceState::Available(facts))
}
