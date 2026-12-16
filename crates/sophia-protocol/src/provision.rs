//! Request records shared by the provisioning export and the issuer channel.
use serde::{Deserialize, Deserializer};
use std::num::NonZeroU64;

pub const ATTACH: &[u8] = b"sophia-provision-v1";
pub const API: &[u8] = b"sophia_provision_v1\ntransport=9P2000.L\nticket_bytes=32\nrequest=issue,renew,revoke,revoke-all,list\n";
pub const MAX_PACKET: usize = 48 + 64;

#[derive(Clone, PartialEq, Eq)]
pub enum Request {
    Issue(String),
    Renew(NonZeroU64),
    Revoke(NonZeroU64),
    RevokeAll,
    List,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire<'a> {
    version: u32,
    operation: &'a str,
    #[serde(deserialize_with = "required")]
    recipe: Option<String>,
    #[serde(deserialize_with = "required")]
    grant: Option<NonZeroU64>,
}
fn required<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
fn recipe(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
}
impl Request {
    pub fn from_json(data: &[u8]) -> Option<Self> {
        let wire: Wire<'_> = serde_json::from_slice(data).ok()?;
        match (wire.version, wire.operation, wire.recipe, wire.grant) {
            (1, "issue", Some(s), None) if recipe(&s) => Some(Self::Issue(s)),
            (1, "renew", None, Some(g)) => Some(Self::Renew(g)),
            (1, "revoke", None, Some(g)) => Some(Self::Revoke(g)),
            (1, "revoke-all", None, None) => Some(Self::RevokeAll),
            (1, "list", None, None) => Some(Self::List),
            _ => None,
        }
    }

    pub fn from_packet(data: &[u8]) -> Option<(&[u8; 32], Self)> {
        if !(48..=MAX_PACKET).contains(&data.len()) || data[..4] != 1u32.to_le_bytes() {
            return None;
        }
        let op = u32::from_le_bytes(data[4..8].try_into().ok()?);
        let arg = NonZeroU64::new(u64::from_le_bytes(data[40..48].try_into().ok()?));
        let request = match (op, arg, &data[48..]) {
            (1, None, bytes) => {
                let s = std::str::from_utf8(bytes).ok()?;
                if !recipe(s) {
                    return None;
                }
                Self::Issue(s.to_owned())
            }
            (2, Some(g), []) => Self::Renew(g),
            (3, Some(g), []) => Self::Revoke(g),
            (4, None, []) => Self::RevokeAll,
            (5, None, []) => Self::List,
            _ => return None,
        };
        Some((data[8..40].try_into().ok()?, request))
    }
}

/// Only issuer-scoped, live entries may be included in a list response.
#[derive(serde::Serialize)]
pub struct ListedGrant {
    pub grant: NonZeroU64,
    pub recipe: String,
    pub lifetime: u64,
}

pub enum Outcome {
    Denied,
    Unknown,
    Unavailable,
    Done,
    List(Vec<ListedGrant>),
    Granted {
        grant: NonZeroU64,
        directory: String,
        lifetime: u64,
    },
}

impl Outcome {
    pub fn encode(self) -> Vec<u8> {
        #[derive(serde::Serialize)]
        struct ResultRecord {
            version: u32,
            status: &'static str,
            grant: Option<NonZeroU64>,
            directory: Option<String>,
            lifetime: Option<u64>,
            grants: Option<Vec<ListedGrant>>,
        }
        let mut record = ResultRecord {
            version: 1,
            status: "done",
            grant: None,
            directory: None,
            lifetime: None,
            grants: None,
        };
        match self {
            Self::Denied => record.status = "denied",
            Self::Unknown => record.status = "unknown",
            Self::Unavailable => record.status = "unavailable",
            Self::Done => (),
            Self::List(entries) => record.grants = Some(entries),
            Self::Granted {
                grant,
                directory,
                lifetime,
            } => {
                record.status = "granted";
                record.grant = Some(grant);
                record.directory = Some(directory);
                record.lifetime = Some(lifetime);
            }
        }
        serde_json::to_vec(&record).expect("provisioning result contains only strings and integers")
    }
}
