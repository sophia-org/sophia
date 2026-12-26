//! Shell r10 owned-ring framing, defined by protocol/sophia-owned-ring-v1.kdl.
//! The SDK's codec, which clients use too, owns the bytes. These are the
//! receiver's types for the same records, and the offer's size limit.
//! Parsing proves shape only, never authorization, source custody or freshness.
//! Only the authenticated r10 owned-ring file may accept these records.
use crate::{OwnedCopyImageRequest, OwnedRingGeometry, OwnedSlotIdentity};
use sophia_protocol::shell_files::{
    RingControl, RingEvent, RingIdentity, RingOffer, RingRegistration,
};
use sophia_protocol::{ContentAllocationId, ContentGrant, ContentOutputId, ContentResourceId};

pub use sophia_protocol::shell_files::OWNED_RING_CONTROL_FILE as CONTROL_FILE;
pub use sophia_protocol::shell_files::RingEventKind as EventKind;
pub const REVISION: u16 = sophia_protocol::SOPHIA_SHELL_OWNED_RING_REVISION;
pub const CAPABILITY: u64 = 1 << 15;
pub const SOURCE_KIND: u32 = sophia_protocol::shell_files::SHELL_IMAGE_SOURCE_OWNED_RING;
pub const EVENT_BYTES: usize = 120;
const SOURCE: &[u8; 4] = b"D4F1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub grant: ContentGrant,
    pub channel: u64,
    pub ring: u64,
    pub generation: u64,
}
impl From<Identity> for RingIdentity {
    fn from(value: Identity) -> Self {
        Self {
            connection_epoch: value.grant.connection_epoch,
            content_grant_epoch: value.grant.content_grant_epoch,
            channel_generation: value.channel,
            ring: value.ring,
            generation: value.generation,
        }
    }
}
impl From<RingIdentity> for Identity {
    fn from(value: RingIdentity) -> Self {
        Self {
            grant: ContentGrant {
                connection_epoch: value.connection_epoch,
                content_grant_epoch: value.content_grant_epoch,
            },
            channel: value.channel_generation,
            ring: value.ring,
            generation: value.generation,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registration {
    pub identity: Identity,
    pub slots: usize,
    pub pixels: usize,
}
impl Registration {
    pub fn geometry(self) -> std::io::Result<OwnedRingGeometry> {
        OwnedRingGeometry::new(self.slots, self.pixels)
    }
    fn record(self) -> RingRegistration {
        RingRegistration {
            identity: self.identity.into(),
            slots: u32::try_from(self.slots).unwrap_or(u32::MAX),
            capacity: self.pixels as u64,
        }
    }
    pub fn encode(self) -> Vec<u8> {
        self.record().encode()
    }
    pub fn source_packet(self) -> Vec<u8> {
        self.record().source_packet()
    }
    pub fn decode_source(bytes: &[u8]) -> Option<Self> {
        RingRegistration::decode_source(bytes).ok()?.try_into().ok()
    }
}
impl TryFrom<RingRegistration> for Registration {
    type Error = std::num::TryFromIntError;
    fn try_from(value: RingRegistration) -> Result<Self, Self::Error> {
        Ok(Self {
            identity: value.identity.into(),
            slots: value.slots.try_into()?,
            pixels: value.capacity.try_into()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer {
    pub identity: Identity,
    pub request: OwnedCopyImageRequest,
}
impl From<RingOffer> for Offer {
    fn from(value: RingOffer) -> Self {
        Self {
            identity: value.identity.into(),
            request: OwnedCopyImageRequest {
                slot: OwnedSlotIdentity {
                    offer: value.offer_id,
                    slot: value.slot as usize,
                    generation: value.slot_generation,
                },
                resource: ContentResourceId {
                    id: value.resource,
                    generation: value.resource_generation,
                },
                allocation: ContentAllocationId {
                    id: value.allocation,
                    generation: value.allocation_generation,
                },
                output: ContentOutputId {
                    id: value.output,
                    generation: value.output_generation,
                },
                topology_generation: value.topology_generation,
                width: value.width,
                height: value.height,
            },
        }
    }
}
impl Offer {
    pub fn encode(self) -> Vec<u8> {
        let r = self.request;
        RingOffer {
            identity: self.identity.into(),
            offer_id: r.slot.offer,
            slot: u32::try_from(r.slot.slot).unwrap_or(u32::MAX),
            slot_generation: r.slot.generation,
            resource: r.resource.id,
            resource_generation: r.resource.generation,
            allocation: r.allocation.id,
            allocation_generation: r.allocation.generation,
            output: r.output.id,
            output_generation: r.output.generation,
            topology_generation: r.topology_generation,
            width: r.width,
            height: r.height,
        }
        .encode()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Register(Registration),
    Offer(Offer),
}
impl Control {
    /// An offer larger than any slot is refused here, before it is looked up.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match RingControl::decode(bytes).ok()? {
            RingControl::Register(value) => value.try_into().ok().map(Self::Register),
            RingControl::Offer(value) => {
                let pixels = value.resource_bytes()?.try_into().ok()?;
                OwnedRingGeometry::new(1, pixels).ok()?;
                Some(Self::Offer(value.into()))
            }
        }
    }
    pub fn identity(self) -> Identity {
        match self {
            Self::Register(v) => v.identity,
            Self::Offer(v) => v.identity,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub identity: Identity,
    pub sequence: u64,
    pub slot: OwnedSlotIdentity,
    pub resource: ContentResourceId,
    pub reason: u16,
    /// 1 means generation mismatch; 0 is not a claim of pixel authentication.
    pub changed_generation: bool,
}
impl Event {
    pub fn ring(kind: EventKind, identity: Identity, reason: u16) -> Self {
        Self {
            kind,
            identity,
            sequence: 0,
            slot: OwnedSlotIdentity {
                offer: 0,
                slot: 0,
                generation: 0,
            },
            resource: ContentResourceId::default(),
            reason,
            changed_generation: false,
        }
    }
    pub fn encode(self) -> Vec<u8> {
        RingEvent {
            kind: self.kind,
            identity: self.identity.into(),
            sequence: self.sequence,
            offer_id: self.slot.offer,
            slot: u32::try_from(self.slot.slot).unwrap_or(u32::MAX),
            slot_generation: self.slot.generation,
            resource: self.resource.id,
            resource_generation: self.resource.generation,
            reason: self.reason,
            changed_generation: self.changed_generation,
        }
        .encode()
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let value = RingEvent::decode(bytes).ok()?;
        Some(Self {
            kind: value.kind,
            identity: value.identity.into(),
            sequence: value.sequence,
            slot: OwnedSlotIdentity {
                offer: value.offer_id,
                slot: value.slot as usize,
                generation: value.slot_generation,
            },
            resource: ContentResourceId {
                id: value.resource,
                generation: value.resource_generation,
            },
            reason: value.reason,
            changed_generation: value.changed_generation,
        })
    }
}

pub fn is_source(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(SOURCE)
}
