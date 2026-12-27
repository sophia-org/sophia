//! Draft native application file records, defined by
//! `protocol/sophia-application-files-v1.kdl`. These values prove shape only.
//! The export owns names, custody, serials, deadlines and queues.
use crate::BinaryCodecError;
use crate::byte_cursor::{Cursor, push_i32, push_u8, push_u16, push_u32, push_u64};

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

/// Why a lease ended, or what was held under it was cancelled. No record names
/// a session lock: it is `Ended`, as every ordinary loss is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum LeaseLoss {
    Ended = 1,
    KeymapChanged = 2,
    /// The application did not acknowledge in time, or its queue was full.
    Stalled = 3,
}

impl LeaseLoss {
    fn decode(value: u32) -> Result<Self, BinaryCodecError> {
        Ok(match value {
            1 => Self::Ended,
            2 => Self::KeymapChanged,
            3 => Self::Stalled,
            _ => return Err(cause(value)),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum CancelScope {
    Keys = 1,
    Pointer = 2,
}

/// The modifiers in effect: 0 Shift, 1 Control, 2 Alt, 3 Logo, 4 Caps Lock,
/// 5 Num Lock, 6 Level 3. Bit 7 is reserved and never set.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WindowModifiers(u8);

impl WindowModifiers {
    /// No modifier at all.
    pub const NONE: Self = Self(0);

    pub fn new(bits: u8) -> Option<Self> {
        (bits & 0x80 == 0).then_some(Self(bits))
    }

    pub fn bits(self) -> u8 {
        self.0
    }
}

/// The body of an Input. Positions are in window-local logical pixels and may
/// lie outside the window. Codes are those of evdev.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowInput {
    /// Only a press repeats.
    Key {
        code: u32,
        pressed: bool,
        repeat: bool,
        modifiers: WindowModifiers,
    },
    Button {
        code: u32,
        pressed: bool,
        modifiers: WindowModifiers,
        x: i32,
        y: i32,
    },
    Motion {
        x: i32,
        y: i32,
    },
    /// In 120ths of a step.
    Scroll {
        x: i32,
        y: i32,
    },
    Enter {
        x: i32,
        y: i32,
    },
    Leave,
}

impl WindowInput {
    /// The header's flags, then the kind, the state, the code and the position.
    fn parts(self) -> (u16, u8, u8, u32, i32, i32) {
        let held = |modifiers: WindowModifiers| u16::from(modifiers.0) << 8;
        match self {
            Self::Key {
                code,
                pressed,
                repeat,
                modifiers,
            } => {
                let flags = held(modifiers) | u16::from(repeat);
                (flags, 1, u8::from(pressed), code, 0, 0)
            }
            Self::Button {
                code,
                pressed,
                modifiers,
                x,
                y,
            } => (held(modifiers), 2, u8::from(pressed), code, x, y),
            Self::Motion { x, y } => (0, 3, 0, 0, x, y),
            Self::Scroll { x, y } => (0, 4, 0, 0, x, y),
            Self::Enter { x, y } => (0, 5, 0, 0, x, y),
            Self::Leave => (0, 6, 0, 0, 0, 0),
        }
    }

    /// Whether the values fit the record.
    pub fn is_valid(self) -> bool {
        match self {
            Self::Key {
                code,
                pressed,
                repeat,
                ..
            } => (1..=767).contains(&code) && (pressed || !repeat),
            Self::Button { code, .. } => (272..=276).contains(&code),
            _ => true,
        }
    }

    fn decode(flags: u16, body: &mut Cursor<'_>) -> Result<Self, BinaryCodecError> {
        if body.u16()? != 16 {
            return Err(BinaryCodecError::InvalidRecord("length"));
        }
        let (kind, state, code) = (body.u8()?, body.u8()?, body.u32()?);
        let (x, y) = (body.i32()?, body.i32()?);
        let modifiers = WindowModifiers((flags >> 8) as u8);
        let input = match kind {
            1 => Self::Key {
                code,
                pressed: state == 1,
                repeat: flags & 1 == 1,
                modifiers,
            },
            2 => Self::Button {
                code,
                pressed: state == 1,
                modifiers,
                x,
                y,
            },
            3 => Self::Motion { x, y },
            4 => Self::Scroll { x, y },
            5 => Self::Enter { x, y },
            6 => Self::Leave,
            _ => return Err(BinaryCodecError::InvalidRecord("input kind")),
        };
        // Whatever this kind does not carry must be zero, bit 7 of the
        // modifiers included.
        let whole = input.parts() == (flags, kind, state, code, x, y);
        if !whole || modifiers.0 & 0x80 != 0 || !input.is_valid() {
            return Err(BinaryCodecError::InvalidRecord("input"));
        }
        Ok(input)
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

/// What the application reads from `windows/<name>/events`.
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
    /// Starts a keyboard lease.
    Focus {
        serial: u64,
        lease: u64,
        time: u64,
        keymap: u32,
        modifiers: WindowModifiers,
        group: u32,
    },
    Unfocus {
        serial: u64,
        lease: u64,
        time: u64,
        cause: LeaseLoss,
    },
    Input {
        serial: u64,
        lease: u64,
        time: u64,
        input: WindowInput,
    },
    Cancel {
        serial: u64,
        lease: u64,
        time: u64,
        scope: CancelScope,
        cause: LeaseLoss,
    },
    Layout {
        serial: u64,
        lease: u64,
        time: u64,
        group: u32,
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
        // A window's own records name no lease. Every other must.
        let (kind, serial, lease, time) = match self {
            Self::Configure { serial, time, .. } => (1, serial, None, time),
            Self::Focus {
                serial,
                lease,
                time,
                ..
            } => (2, serial, Some(lease), time),
            Self::Unfocus {
                serial,
                lease,
                time,
                ..
            } => (3, serial, Some(lease), time),
            Self::Input {
                serial,
                lease,
                time,
                ..
            } => (4, serial, Some(lease), time),
            Self::Cancel {
                serial,
                lease,
                time,
                ..
            } => (5, serial, Some(lease), time),
            Self::CloseRequested { serial, time } => (6, serial, None, time),
            Self::End { serial, time, .. } => (7, serial, None, time),
            Self::Layout {
                serial,
                lease,
                time,
                ..
            } => (10, serial, Some(lease), time),
        };
        let flags = match self {
            Self::Input { input, .. } => input.parts().0,
            _ => 0,
        };
        let mut out = flagged(kind, flags, nonzero("serial", serial)?);
        push_u64(
            &mut out,
            lease.map_or(Ok(0), |lease| nonzero("lease", lease))?,
        );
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
            Self::Focus {
                keymap,
                modifiers,
                group,
                ..
            } => {
                push_u32(&mut out, nonzero("keymap", keymap)?);
                push_u32(&mut out, u32::from(modifiers.0));
                push_u32(&mut out, group);
            }
            Self::Unfocus { cause, .. } => push_u32(&mut out, cause as u32),
            Self::Input { input, .. } => {
                if !input.is_valid() {
                    return Err(BinaryCodecError::InvalidRecord("input"));
                }
                let (_, kind, state, code, x, y) = input.parts();
                push_u16(&mut out, 16);
                push_u8(&mut out, kind);
                push_u8(&mut out, state);
                push_u32(&mut out, code);
                push_i32(&mut out, x);
                push_i32(&mut out, y);
            }
            Self::Cancel { scope, cause, .. } => {
                push_u32(&mut out, scope as u32);
                push_u32(&mut out, cause as u32);
            }
            Self::Layout { group, .. } => push_u32(&mut out, group),
            Self::CloseRequested { .. } => {}
            Self::End { cause, .. } => push_u32(&mut out, cause as u32),
        }
        Ok(pad(out))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BinaryCodecError> {
        let (kind, flags, serial, mut body) = open_flagged(bytes)?;
        if !matches!(kind, 1..=7 | 10) {
            return Err(BinaryCodecError::UnknownMessageKind(kind));
        }
        if kind != 4 {
            zero(u64::from(flags))?;
        }
        let serial = nonzero("serial", serial)?;
        let lease = body.u64()?;
        let lease = if matches!(kind, 1 | 6 | 7) {
            zero(lease).map(|()| 0)?
        } else {
            nonzero("lease", lease)?
        };
        let time = body.u64()?;
        let record = match kind {
            1 => Self::Configure {
                serial,
                time,
                width: nonzero("width", body.u32()?)?,
                height: nonzero("height", body.u32()?)?,
                scale: nonzero("scale", body.u32()?)?,
            },
            2 => Self::Focus {
                serial,
                lease,
                time,
                keymap: nonzero("keymap", body.u32()?)?,
                modifiers: u8::try_from(body.u32()?)
                    .ok()
                    .and_then(WindowModifiers::new)
                    .ok_or(BinaryCodecError::InvalidRecord("modifiers"))?,
                group: body.u32()?,
            },
            3 => Self::Unfocus {
                serial,
                lease,
                time,
                cause: LeaseLoss::decode(body.u32()?)?,
            },
            4 => Self::Input {
                serial,
                lease,
                time,
                input: WindowInput::decode(flags, &mut body)?,
            },
            5 => Self::Cancel {
                serial,
                lease,
                time,
                scope: match body.u32()? {
                    1 => CancelScope::Keys,
                    2 => CancelScope::Pointer,
                    value => {
                        return Err(BinaryCodecError::InvalidEnum {
                            field: "scope",
                            value,
                        });
                    }
                },
                cause: LeaseLoss::decode(body.u32()?)?,
            },
            6 => Self::CloseRequested { serial, time },
            7 => Self::End {
                serial,
                time,
                cause: WindowEnd::decode(body.u32()?)?,
            },
            _ => Self::Layout {
                serial,
                lease,
                time,
                group: body.u32()?,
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
    flagged(kind, 0, serial)
}

fn flagged(kind: u16, flags: u16, serial: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(APPLICATION_RECORD_BYTES);
    out.extend_from_slice(b"SAW1");
    push_u16(&mut out, kind);
    push_u16(&mut out, flags);
    push_u64(&mut out, serial);
    out
}

/// Zeroes for the reserved tail. No record is longer than the array.
fn pad(record: Vec<u8>) -> ApplicationRecordBytes {
    let mut out = [0; APPLICATION_RECORD_BYTES];
    out[..record.len()].copy_from_slice(&record);
    out
}

/// The kind, the serial and the rest of one whole record without flags.
fn open(bytes: &[u8]) -> Result<(u16, u64, Cursor<'_>), BinaryCodecError> {
    let (kind, flags, serial, cursor) = open_flagged(bytes)?;
    zero(u64::from(flags))?;
    Ok((kind, serial, cursor))
}

fn open_flagged(bytes: &[u8]) -> Result<(u16, u16, u64, Cursor<'_>), BinaryCodecError> {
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
    let flags = cursor.u16()?;
    let serial = cursor.u64()?;
    Ok((kind, flags, serial, cursor))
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
