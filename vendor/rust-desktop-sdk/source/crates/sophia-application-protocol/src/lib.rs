//! Native application files v1. Parsing checks the record, not the lifetime
//! of a window, the order of requests or ownership of a lease.
pub const BYTES: usize = 48;
pub const NO_PIXEL_PATH: u32 = 4;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Stream {
    Request,
    Answer,
    Event,
    Ack,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Record {
    pub serial: u64,
    pub body: Body,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Body {
    Create {
        width: u32,
        height: u32,
    },
    Retire {
        window: u64,
    },
    Created {
        request: u64,
        window: u64,
    },
    Refused {
        request: u64,
        cause: u32,
    },
    Retired {
        window: u64,
        cause: u32,
    },
    Event {
        lease: u64,
        time_us: u64,
        event: Event,
    },
    Ack,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Event {
    Configure {
        width: u32,
        height: u32,
        scale: u32,
    },
    Focus {
        keymap: u32,
        modifiers: u8,
        group: u32,
    },
    Unfocus {
        cause: u32,
    },
    Input(Input),
    Cancel {
        scope: u32,
        cause: u32,
    },
    CloseRequested,
    End {
        cause: u32,
    },
    Layout {
        group: u32,
    },
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Input {
    Key {
        code: u32,
        down: bool,
        repeat: bool,
        modifiers: u8,
    },
    Button {
        code: u32,
        down: bool,
        modifiers: u8,
        x: i32,
        y: i32,
    },
    Motion {
        x: i32,
        y: i32,
    },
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

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Invalid;

type Bytes = [u8; BYTES];
fn require(test: bool) -> Result<(), Invalid> {
    test.then_some(()).ok_or(Invalid)
}
fn word(b: &Bytes, at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn wide(b: &Bytes, at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}
fn set(b: &mut Bytes, at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_name(b: &mut Bytes, at: usize, window: u64) -> Result<(), Invalid> {
    require(window != 0)?;
    for i in 0..16 {
        b[at + i] = b"0123456789abcdef"[((window >> (60 - 4 * i)) & 15) as usize];
    }
    Ok(())
}
fn name(b: &Bytes, at: usize) -> Result<u64, Invalid> {
    let digits = std::str::from_utf8(&b[at..at + 16]).map_err(|_| Invalid)?;
    u64::from_str_radix(digits, 16).map_err(|_| Invalid)
}

impl Input {
    fn write(self, b: &mut Bytes) -> Result<(), Invalid> {
        b[32] = 16;
        let (kind, x, y) = match self {
            Self::Key {
                code,
                down,
                repeat,
                modifiers,
            } => {
                require((1..=767).contains(&code) && (!repeat || down))?;
                b[6] = repeat.into();
                b[7] = modifiers;
                b[35] = down.into();
                set(b, 36, code);
                (1, 0, 0)
            }
            Self::Button {
                code,
                down,
                modifiers,
                x,
                y,
            } => {
                require((272..=276).contains(&code))?;
                b[7] = modifiers;
                b[35] = down.into();
                set(b, 36, code);
                (2, x, y)
            }
            Self::Motion { x, y } => (3, x, y),
            Self::Scroll { x, y } => (4, x, y),
            Self::Enter { x, y } => (5, x, y),
            Self::Leave => (6, 0, 0),
        };
        b[34] = kind;
        set(b, 40, x as u32);
        set(b, 44, y as u32);
        Ok(())
    }

    fn read(b: &Bytes) -> Result<Self, Invalid> {
        let (x, y) = (word(b, 40) as i32, word(b, 44) as i32);
        let code = word(b, 36);
        let down = b[35] == 1;
        let modifiers = b[7];
        Ok(match b[34] {
            1 => Self::Key {
                code,
                down,
                repeat: b[6] == 1,
                modifiers,
            },
            2 => Self::Button {
                code,
                down,
                modifiers,
                x,
                y,
            },
            3 => Self::Motion { x, y },
            4 => Self::Scroll { x, y },
            5 => Self::Enter { x, y },
            6 => Self::Leave,
            _ => return Err(Invalid),
        })
    }
}

impl Event {
    pub fn needs_ack(self) -> bool {
        !matches!(
            self,
            Self::End { .. } | Self::Input(Input::Motion { .. } | Input::Scroll { .. })
        )
    }
    fn write(self, b: &mut Bytes, lease: u64) -> Result<u16, Invalid> {
        require(
            (lease == 0)
                == matches!(
                    self,
                    Self::Configure { .. } | Self::CloseRequested | Self::End { .. }
                ),
        )?;
        let (kind, a, c, d) = match self {
            Self::Configure {
                width,
                height,
                scale,
            } if width != 0 && height != 0 && scale != 0 => (1, width, height, scale),
            Self::Focus {
                keymap,
                modifiers,
                group,
            } if keymap != 0 => (2, keymap, modifiers.into(), group),
            Self::Unfocus {
                cause: cause @ 1..=3,
            } => (3, cause, 0, 0),
            Self::Input(input) => {
                input.write(b)?;
                return Ok(4);
            }
            Self::Cancel {
                scope: scope @ 1..=2,
                cause: cause @ 1..=3,
            } => (5, scope, cause, 0),
            Self::CloseRequested => (6, 0, 0, 0),
            Self::End {
                cause: cause @ 1..=4,
            } => (7, cause, 0, 0),
            Self::Layout { group } => (10, group, 0, 0),
            _ => return Err(Invalid),
        };
        set(b, 32, a);
        set(b, 36, c);
        set(b, 40, d);
        Ok(kind)
    }
    fn read(b: &Bytes, kind: u16) -> Result<Self, Invalid> {
        let (a, c, d) = (word(b, 32), word(b, 36), word(b, 40));
        Ok(match kind {
            1 => Self::Configure {
                width: a,
                height: c,
                scale: d,
            },
            2 => Self::Focus {
                keymap: a,
                modifiers: c.try_into().map_err(|_| Invalid)?,
                group: d,
            },
            3 => Self::Unfocus { cause: a },
            4 => Self::Input(Input::read(b)?),
            5 => Self::Cancel { scope: a, cause: c },
            6 => Self::CloseRequested,
            7 => Self::End { cause: a },
            10 => Self::Layout { group: a },
            _ => return Err(Invalid),
        })
    }
}

impl Record {
    pub fn stream(self) -> Stream {
        match self.body {
            Body::Create { .. } | Body::Retire { .. } => Stream::Request,
            Body::Created { .. } | Body::Refused { .. } | Body::Retired { .. } => Stream::Answer,
            Body::Event { .. } => Stream::Event,
            Body::Ack => Stream::Ack,
        }
    }
    pub fn encode(self) -> Result<Bytes, Invalid> {
        require((self.serial == 0) == matches!(self.body, Body::Retire { .. }))?;
        let mut b = [0; BYTES];
        b[..4].copy_from_slice(b"SAW1");
        b[8..16].copy_from_slice(&self.serial.to_le_bytes());
        let kind: u16 = match self.body {
            Body::Create { width, height } => {
                set(&mut b, 16, width);
                set(&mut b, 20, height);
                1
            }
            Body::Created { request, window } => {
                require(request != 0)?;
                b[16..24].copy_from_slice(&request.to_le_bytes());
                put_name(&mut b, 24, window)?;
                2
            }
            Body::Refused { request, cause } => {
                require(request != 0 && (1..=5).contains(&cause))?;
                b[16..24].copy_from_slice(&request.to_le_bytes());
                set(&mut b, 24, cause);
                3
            }
            Body::Retire { window } => {
                put_name(&mut b, 16, window)?;
                4
            }
            Body::Retired { window, cause } => {
                require((1..=4).contains(&cause))?;
                put_name(&mut b, 16, window)?;
                set(&mut b, 32, cause);
                5
            }
            Body::Event {
                lease,
                time_us,
                event,
            } => {
                b[16..24].copy_from_slice(&lease.to_le_bytes());
                b[24..32].copy_from_slice(&time_us.to_le_bytes());
                event.write(&mut b, lease)?
            }
            Body::Ack => 8,
        };
        b[4..6].copy_from_slice(&kind.to_le_bytes());
        Ok(b)
    }
    pub fn decode(stream: Stream, bytes: &[u8]) -> Result<Self, Invalid> {
        let b: &Bytes = bytes.try_into().map_err(|_| Invalid)?;
        let kind = u16::from_le_bytes([b[4], b[5]]);
        let body = match (stream, kind) {
            (Stream::Request, 1) => Body::Create {
                width: word(b, 16),
                height: word(b, 20),
            },
            (Stream::Answer, 2) => Body::Created {
                request: wide(b, 16),
                window: name(b, 24)?,
            },
            (Stream::Answer, 3) => Body::Refused {
                request: wide(b, 16),
                cause: word(b, 24),
            },
            (Stream::Request, 4) => Body::Retire {
                window: name(b, 16)?,
            },
            (Stream::Answer, 5) => Body::Retired {
                window: name(b, 16)?,
                cause: word(b, 32),
            },
            (Stream::Event, kind) => Body::Event {
                lease: wide(b, 16),
                time_us: wide(b, 24),
                event: Event::read(b, kind)?,
            },
            (Stream::Ack, 8) => Body::Ack,
            _ => return Err(Invalid),
        };
        let record = Self {
            serial: wide(b, 8),
            body,
        };
        // Includes every unused byte, the name alphabet and all flag bits.
        require(record.encode()? == *b)?;
        Ok(record)
    }
}
