//! Application-only snapshots and state on pixel-channel-v1.
//! File state, serial order and authority are checked outside the codec.
use super::*;

codes! {
    /// Why the channel ended for this connection.
    ChannelClosedReason, "reason" {
        PeerDisconnect = 1,
        ProtocolFault = 2,
        HelloTimeout = 3,
        GrantRevoked = 4,
    }
}

/// The first record on each open. Grant limits are fixed ceilings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Channel {
    pub serial: u64,
    pub epochs: Epochs,
    pub max_slot_bytes: u64,
    pub max_grant_bytes: u64,
    pub max_width: u32,
    pub max_height: u32,
    pub max_slots: u32,
    pub hello_timeout_ms: u32,
    pub validation_timeout_ms: u32,
    pub endpoint_length: u32,
    /// One ASCII filename, zero-padded only if shorter than 64 bytes.
    pub endpoint: [u8; 64],
}

impl Body for Channel {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            serial: cursor.u64()?,
            epochs: Epochs::read(cursor)?,
            max_slot_bytes: cursor.u64()?,
            max_grant_bytes: cursor.u64()?,
            max_width: cursor.u32()?,
            max_height: cursor.u32()?,
            max_slots: cursor.u32()?,
            hello_timeout_ms: cursor.u32()?,
            validation_timeout_ms: cursor.u32()?,
            endpoint_length: cursor.u32()?,
            endpoint: cursor.slice(64)?.try_into().expect("fixed endpoint field"),
        };
        zeros(cursor, 16)?;
        Ok(record)
    }

    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        self.epochs.write(out);
        put64(out, self.max_slot_bytes);
        put64(out, self.max_grant_bytes);
        put32(out, self.max_width);
        put32(out, self.max_height);
        put32(out, self.max_slots);
        put32(out, self.hello_timeout_ms);
        put32(out, self.validation_timeout_ms);
        put32(out, self.endpoint_length);
        out.extend_from_slice(&self.endpoint);
        put_zeros(out, 16);
    }

    fn check(&self, role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        self.epochs.check()?;
        RingGeometry {
            slots: self.max_slots,
            capacity: self.max_slot_bytes,
        }
        .check(role)?;
        nonzero(self.max_grant_bytes, "max_grant_bytes")?;
        nonzero(self.max_width, "max_width")?;
        nonzero(self.max_height, "max_height")?;
        nonzero(self.hello_timeout_ms, "hello_timeout_ms")?;
        nonzero(self.validation_timeout_ms, "validation_timeout_ms")?;
        require((1..=64).contains(&self.endpoint_length), "endpoint_length")?;
        let (name, padding) = self.endpoint.split_at(self.endpoint_length as usize);
        require(
            !matches!(name, b"." | b"..")
                && name
                    .iter()
                    .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
                && padding.iter().all(|&b| b == 0),
            "endpoint",
        )
    }
}

/// Hello was accepted and the channel is open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChannelReady {
    pub serial: u64,
    pub channel_generation: u64,
}

impl Body for ChannelReady {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            serial: cursor.u64()?,
            channel_generation: cursor.u64()?,
        };
        zeros(cursor, 136)?;
        Ok(record)
    }
    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        put64(out, self.channel_generation);
        put_zeros(out, 136);
    }
    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        nonzero(self.channel_generation, "channel_generation")
    }
}

/// No channel remains for this connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChannelClosed {
    pub serial: u64,
    pub channel_generation: u64,
    pub reason: ChannelClosedReason,
}

impl Body for ChannelClosed {
    fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let record = Self {
            serial: cursor.u64()?,
            channel_generation: cursor.u64()?,
            reason: ChannelClosedReason::from_wire(cursor.u32()?.into())?,
        };
        zeros(cursor, 132)?;
        Ok(record)
    }
    fn write(&self, out: &mut Vec<u8>) {
        put64(out, self.serial);
        put64(out, self.channel_generation);
        put32(out, self.reason as u32);
        put_zeros(out, 132);
    }
    fn check(&self, _role: Role) -> Result<()> {
        nonzero(self.serial, "serial")?;
        nonzero(self.channel_generation, "channel_generation")
    }
}
