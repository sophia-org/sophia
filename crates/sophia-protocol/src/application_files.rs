//! Draft native application file records, defined by
//! `protocol/sophia-application-files-v1.kdl`. These values prove shape only.
//! The export owns names, custody, serials, deadlines and queues.
use crate::BinaryCodecError;
use crate::byte_cursor::{Cursor, push_u16, push_u32, push_u64};

/// Every record of `app-v1` and `events` has this length.
pub const APPLICATION_RECORD_BYTES: usize = 48;
pub type ApplicationRecordBytes = [u8; APPLICATION_RECORD_BYTES];

/// A window's directory name: 16 lowercase hexadecimal digits, never all zero.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WindowName([u8; 16]);

impl WindowName {
    /// The name of a nonzero number.
    pub fn from_raw(raw: u64) -> Option<Self> {
        let mut name = [0; 16];
        name.copy_from_slice(format!("{raw:016x}").as_bytes());
        Self::parse(&name)
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let name: [u8; 16] = bytes.try_into().ok()?;
        let digits = name.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        (digits && name != [b'0'; 16]).then_some(Self(name))
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

/// Why a Create was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum CreateRefusal {
    WindowLimit = 1,
    /// A budget that may clear.
    Budget = 2,
    NotPermitted = 3,
    NoPixelPath = 4,
    /// A limit that cannot admit the window before Session ends.
    NeverFits = 5,
}

impl CreateRefusal {
    fn decode(value: u32) -> Result<Self, BinaryCodecError> {
        Ok(match value {
            1 => Self::WindowLimit,
            2 => Self::Budget,
            3 => Self::NotPermitted,
            4 => Self::NoPixelPath,
            5 => Self::NeverFits,
            _ => return Err(cause(value)),
        })
    }
}

/// Why a window ended, in Retired and in End.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum WindowEnd {
    Requested = 1,
    Policy = 2,
    Revoked = 3,
    Budget = 4,
}

impl WindowEnd {
    fn decode(value: u32) -> Result<Self, BinaryCodecError> {
        Ok(match value {
            1 => Self::Requested,
            2 => Self::Policy,
            3 => Self::Revoked,
            4 => Self::Budget,
            _ => return Err(cause(value)),
        })
    }
}

/// What the application writes to `app-v1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppRequest {
    /// Zero in a dimension means no preference.
    Create {
        request: u64,
        width: u32,
        height: u32,
    },
    Retire {
        window: WindowName,
    },
}

/// What the application reads from `app-v1`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppReply {
    Created {
        serial: u64,
        request: u64,
        window: WindowName,
    },
    Refused {
        serial: u64,
        request: u64,
        cause: CreateRefusal,
    },
    Retired {
        serial: u64,
        window: WindowName,
        cause: WindowEnd,
    },
}

/// What the application reads from `windows/<name>/events`, without input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowEvent {
    /// `scale` is in 120ths.
    Configure {
        serial: u64,
        time: u64,
        width: u32,
        height: u32,
        scale: u32,
    },
    CloseRequested {
        serial: u64,
        time: u64,
    },
    End {
        serial: u64,
        time: u64,
        cause: WindowEnd,
    },
}

/// What the application writes to `windows/<name>/events`: the serial of the
/// transition that it acknowledges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowAck {
    pub serial: u64,
}

impl AppRequest {
    pub fn encode(self) -> Result<ApplicationRecordBytes, BinaryCodecError> {
        match self {
            Self::Create {
                request,
                width,
                height,
            } => {
                let mut out = header(1, nonzero("request", request)?);
                push_u32(&mut out, width);
                push_u32(&mut out, height);
                Ok(pad(out))
            }
            Self::Retire { window } => {
                let mut out = header(4, 0);
                out.extend_from_slice(window.as_bytes());
                Ok(pad(out))
            }
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        let (kind, serial, mut body) = open(bytes)?;
        let record = match kind {
            1 => Self::Create {
                request: nonzero("request", serial)?,
                width: body.u32()?,
                height: body.u32()?,
            },
            4 => {
                zero(serial)?;
                Self::Retire {
                    window: window(&mut body)?,
                }
            }
            _ => return Err(BinaryCodecError::UnknownMessageKind(kind)),
        };
        close(body)?;
        Ok(record)
    }
}

impl AppReply {
    pub fn encode(self) -> Result<ApplicationRecordBytes, BinaryCodecError> {
        let out = match self {
            Self::Created {
                serial,
                request,
                window,
            } => {
                let mut out = header(2, nonzero("serial", serial)?);
                push_u64(&mut out, nonzero("request", request)?);
                out.extend_from_slice(window.as_bytes());
                out
            }
            Self::Refused {
                serial,
                request,
                cause,
            } => {
                let mut out = header(3, nonzero("serial", serial)?);
                push_u64(&mut out, nonzero("request", request)?);
                push_u32(&mut out, cause as u32);
                out
            }
            Self::Retired {
                serial,
                window,
                cause,
            } => {
                let mut out = header(5, nonzero("serial", serial)?);
                out.extend_from_slice(window.as_bytes());
                push_u32(&mut out, cause as u32);
                out
            }
        };
        Ok(pad(out))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        let (kind, serial, mut body) = open(bytes)?;
        if !matches!(kind, 2 | 3 | 5) {
            return Err(BinaryCodecError::UnknownMessageKind(kind));
        }
        let serial = nonzero("serial", serial)?;
        let record = match kind {
            2 => Self::Created {
                serial,
                request: nonzero("request", body.u64()?)?,
                window: window(&mut body)?,
            },
            3 => Self::Refused {
                serial,
                request: nonzero("request", body.u64()?)?,
                cause: CreateRefusal::decode(body.u32()?)?,
            },
            _ => Self::Retired {
                serial,
                window: window(&mut body)?,
                cause: WindowEnd::decode(body.u32()?)?,
            },
        };
        close(body)?;
        Ok(record)
    }
}

impl WindowEvent {
    pub fn encode(self) -> Result<ApplicationRecordBytes, BinaryCodecError> {
        let (kind, serial, time) = match self {
            Self::Configure { serial, time, .. } => (1, serial, time),
            Self::CloseRequested { serial, time } => (6, serial, time),
            Self::End { serial, time, .. } => (7, serial, time),
        };
        let mut out = header(kind, nonzero("serial", serial)?);
        push_u64(&mut out, 0);
        push_u64(&mut out, time);
        match self {
            Self::Configure {
                width,
                height,
                scale,
                ..
            } => {
                push_u32(&mut out, nonzero("width", width)?);
                push_u32(&mut out, nonzero("height", height)?);
                push_u32(&mut out, nonzero("scale", scale)?);
            }
            Self::CloseRequested { .. } => {}
            Self::End { cause, .. } => push_u32(&mut out, cause as u32),
        }
        Ok(pad(out))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        let (kind, serial, mut body) = open(bytes)?;
        if !matches!(kind, 1 | 6 | 7) {
            return Err(BinaryCodecError::UnknownMessageKind(kind));
        }
        let serial = nonzero("serial", serial)?;
        zero(body.u64()?)?;
        let time = body.u64()?;
        let record = match kind {
            1 => Self::Configure {
                serial,
                time,
                width: nonzero("width", body.u32()?)?,
                height: nonzero("height", body.u32()?)?,
                scale: nonzero("scale", body.u32()?)?,
            },
            6 => Self::CloseRequested { serial, time },
            _ => Self::End {
                serial,
                time,
                cause: WindowEnd::decode(body.u32()?)?,
            },
        };
        close(body)?;
        Ok(record)
    }
}

impl WindowAck {
    pub fn encode(self) -> Result<ApplicationRecordBytes, BinaryCodecError> {
        Ok(pad(header(8, nonzero("serial", self.serial)?)))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        let (kind, serial, body) = open(bytes)?;
        if kind != 8 {
            return Err(BinaryCodecError::UnknownMessageKind(kind));
        }
        let serial = nonzero("serial", serial)?;
        close(body)?;
        Ok(Self { serial })
    }
}

fn header(kind: u16, serial: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(APPLICATION_RECORD_BYTES);
    out.extend_from_slice(b"SAW1");
    push_u16(&mut out, kind);
    push_u16(&mut out, 0);
    push_u64(&mut out, serial);
    out
}

/// Zeroes for the reserved tail. No record is longer than the array.
fn pad(record: Vec<u8>) -> ApplicationRecordBytes {
    let mut out = [0; APPLICATION_RECORD_BYTES];
    out[..record.len()].copy_from_slice(&record);
    out
}

/// The kind, the serial and the rest of one whole record.
fn open(bytes: &[u8]) -> Result<(u16, u64, Cursor<'_>), BinaryCodecError> {
    if bytes.len() > APPLICATION_RECORD_BYTES {
        return Err(BinaryCodecError::TrailingBytes(
            bytes.len() - APPLICATION_RECORD_BYTES,
        ));
    }
    if bytes.len() < APPLICATION_RECORD_BYTES {
        return Err(BinaryCodecError::Truncated);
    }
    let mut cursor = Cursor::new(bytes);
    if cursor.slice(4)? != b"SAW1" {
        return Err(BinaryCodecError::BadMagic);
    }
    let kind = cursor.u16()?;
    zero(u64::from(cursor.u16()?))?;
    let serial = cursor.u64()?;
    Ok((kind, serial, cursor))
}

/// Refuses a reserved tail that is not zero.
fn close(mut body: Cursor<'_>) -> Result<(), BinaryCodecError> {
    while body.finish().is_err() {
        zero(u64::from(body.u8()?))?;
    }
    Ok(())
}

fn window(body: &mut Cursor<'_>) -> Result<WindowName, BinaryCodecError> {
    WindowName::parse(body.slice(16)?).ok_or(BinaryCodecError::InvalidRecord("window"))
}

fn nonzero<T: Default + PartialEq>(field: &'static str, value: T) -> Result<T, BinaryCodecError> {
    if value == T::default() {
        return Err(BinaryCodecError::InvalidRecord(field));
    }
    Ok(value)
}

fn zero(value: u64) -> Result<(), BinaryCodecError> {
    if value != 0 {
        return Err(BinaryCodecError::InvalidRecord("reserved"));
    }
    Ok(())
}

fn cause(value: u32) -> BinaryCodecError {
    BinaryCodecError::InvalidEnum {
        field: "cause",
        value,
    }
}
