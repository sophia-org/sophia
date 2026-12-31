//! `TARGET_POINTER`: target flags, the pointer records and what a client keeps
//! of them.
use super::Limits;
use crate::byte_cursor::Cursor;
use crate::shell::encoding::{ValueError, Wire, fields, reserved};
use crate::shell_files::{
    SHELL_FILE_API_VERSION, SHELL_FILE_HEADER_BYTES, ShellFileCodecError, ShellFileHeader,
    ShellFileKind, ShellFilePayloadError, ShellFileTransactionRecord,
    decode_shell_file_transaction, encode_shell_file_transaction,
};
use crate::{
    ContentAction, ContentAllocationId, ContentGrant, ContentOutputId, ContentTarget,
    ShellContentRecord, TransactionId,
};

/// The word at offset 44 of a target row.
pub const HOVER: u32 = 1;
pub const PRESS: u32 = 2;
pub const STEPS_VERTICAL: u32 = 4;
pub const STEPS_HORIZONTAL: u32 = 8;
pub const DRAG_X: u32 = 16;
pub const DRAG_Y: u32 = 32;

pub const TARGET_BYTES: usize = 48;
/// `Action` of this kind is a release of the secondary button.
pub const ACTION_SECONDARY: u16 = 4;

const STEPS: u32 = STEPS_VERTICAL | STEPS_HORIZONTAL;
const DRAG: u32 = DRAG_X | DRAG_Y;
const FLAGS_AT: usize = 44;
const ACTION_KIND_AT: usize = SHELL_FILE_HEADER_BYTES + 112;
const ACK_KIND: u16 = 283;
const ACK_BYTES: usize = 40;

type Checked<T> = Result<T, ShellFilePayloadError>;

fn require(valid: bool, error: ShellFilePayloadError) -> Checked<()> {
    valid.then_some(()).ok_or(error)
}

/// All permissions are denied if `TARGET_POINTER` was not selected.
fn check_flags(limits: &Limits, flags: u32) -> Checked<()> {
    let allowed = flags & !(HOVER | PRESS | STEPS | DRAG) == 0
        && (flags & HOVER == 0 || limits.hover_granted)
        && (flags & (PRESS | STEPS) == 0 || limits.press_granted)
        && (flags & DRAG == 0 || limits.drag_granted && flags & PRESS != 0);
    require(allowed, ShellFilePayloadError::Value)
}

fn check_target(target: &ContentTarget) -> Checked<()> {
    let r = target.bounds_px;
    let fits = |at: i32, size: u32| {
        at >= 0 && size > 0 && i64::from(at) + i64::from(size) <= i64::from(i32::MAX)
    };
    require(
        target.surface_index < 8
            && target.action_kind == 1
            && target.target_id > 0
            && target.target_generation > 0
            && target.action_id > 0
            && fits(r.x, r.width)
            && fits(r.y, r.height),
        ShellFilePayloadError::Value,
    )
}

pub fn encode_target(limits: &Limits, target: &ContentTarget, flags: u32) -> Checked<Vec<u8>> {
    check_flags(limits, flags)?;
    check_target(target)?;
    let mut row = Vec::with_capacity(TARGET_BYTES);
    target.put(&mut row);
    row[FLAGS_AT..].copy_from_slice(&flags.to_le_bytes());
    Ok(row)
}

pub fn decode_target(limits: &Limits, row: &[u8; TARGET_BYTES]) -> Checked<(ContentTarget, u32)> {
    let mut old = *row;
    let flags = u32::take(&mut Cursor::new(&row[FLAGS_AT..]))?;
    old[FLAGS_AT..].fill(0);
    check_flags(limits, flags)?;
    let target = ContentTarget::take(&mut Cursor::new(&old))?;
    check_target(&target)?;
    Ok((target, flags))
}

/// The presented target that a record names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Place {
    pub output: ContentOutputId,
    pub candidate_generation: u64,
    pub presentation_epoch: u64,
    pub interaction_generation: u64,
    pub allocation: ContentAllocationId,
    pub target_id: u64,
    pub target_generation: u64,
    pub action_id: u64,
}

fields!(Place {
    output: ContentOutputId,
    candidate_generation: u64,
    presentation_epoch: u64,
    interaction_generation: u64,
    allocation: ContentAllocationId,
    target_id: u64,
    target_generation: u64,
    action_id: u64,
});

impl Place {
    const NONE: Self = Self {
        output: ContentOutputId {
            id: 0,
            generation: 0,
        },
        candidate_generation: 0,
        presentation_epoch: 0,
        interaction_generation: 0,
        allocation: ContentAllocationId {
            id: 0,
            generation: 0,
        },
        target_id: 0,
        target_generation: 0,
        action_id: 0,
    };

    fn of(action: &ContentAction) -> Self {
        Self {
            output: action.output,
            candidate_generation: action.candidate_generation,
            presentation_epoch: action.presentation_epoch,
            interaction_generation: action.interaction_generation,
            allocation: action.allocation,
            target_id: action.target_id,
            target_generation: action.target_generation,
            action_id: action.action_id,
        }
    }

    fn is_full(&self) -> bool {
        ![
            self.output.id,
            self.output.generation,
            self.candidate_generation,
            self.presentation_epoch,
            self.interaction_generation,
            self.allocation.id,
            self.allocation.generation,
            self.target_id,
            self.target_generation,
            self.action_id,
        ]
        .contains(&0)
    }
}

/// What a pointer event says. A `reason` is a number of the contract's table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PointerValue {
    /// Over a target with reason 0, or over none with the reason why.
    Hover {
        over: Option<Place>,
        reason: u16,
        sequence: u64,
    },
    Press {
        place: Place,
        press_id: u64,
    },
    /// Outcome 1 is released inside, 2 released outside, 3 cancelled.
    PressEnd {
        press_id: u64,
        outcome: u16,
        reason: u16,
    },
    Drag {
        press_id: u64,
        x: u32,
        y: u32,
        last: bool,
        sequence: u64,
    },
    /// Positive is down or right.
    Steps {
        place: Place,
        vertical: i16,
        horizontal: i16,
        sequence: u64,
    },
}

impl PointerValue {
    fn wire(&self) -> (u16, usize) {
        match self {
            Self::Hover { .. } => (60, 128),
            Self::Press { .. } => (61, 128),
            Self::PressEnd { .. } => (62, 48),
            Self::Drag { .. } => (63, 64),
            Self::Steps { .. } => (64, 128),
        }
    }
}

/// `journal_sequence` is the record header's. The header's epoch is that of
/// `grant`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PointerEvent {
    pub journal_sequence: u64,
    pub transaction: TransactionId,
    pub grant: ContentGrant,
    pub event_id: u64,
    pub value: PointerValue,
}

fn put_header(kind: u16, body: usize, epoch: u64, submission: u64, sequence: u64) -> Vec<u8> {
    let size = SHELL_FILE_HEADER_BYTES + body;
    let mut bytes = Vec::with_capacity(size);
    (size as u32).put(&mut bytes);
    SHELL_FILE_API_VERSION.put(&mut bytes);
    kind.put(&mut bytes);
    epoch.put(&mut bytes);
    submission.put(&mut bytes);
    sequence.put(&mut bytes);
    bytes
}

/// Kind, epoch, submission and sequence of a record of a right length.
fn take_header(cursor: &mut Cursor<'_>, length: usize) -> Checked<(u16, u64, u64, u64)> {
    let size = u32::take(cursor)?;
    require(
        usize::try_from(size) == Ok(length),
        ShellFileCodecError::Length.into(),
    )?;
    require(
        u16::take(cursor)? == SHELL_FILE_API_VERSION,
        ShellFileCodecError::Version.into(),
    )?;
    Ok((
        u16::take(cursor)?,
        u64::take(cursor)?,
        u64::take(cursor)?,
        u64::take(cursor)?,
    ))
}

impl PointerEvent {
    fn check(&self) -> Checked<()> {
        require(
            self.journal_sequence > 0
                && self.transaction.is_valid()
                && self.grant.connection_epoch > 0
                && self.grant.content_grant_epoch > 0
                && self.event_id > 0,
            ShellFilePayloadError::Identity,
        )?;
        let valid = match self.value {
            PointerValue::Hover {
                over,
                reason,
                sequence,
            } => {
                sequence > 0
                    && match over {
                        Some(place) => place.is_full() && reason == 0,
                        None => (1..=8).contains(&reason),
                    }
            }
            PointerValue::Press { place, press_id } => place.is_full() && press_id > 0,
            PointerValue::PressEnd {
                press_id,
                outcome,
                reason,
            } => {
                press_id > 0
                    && match outcome {
                        1 | 2 => reason == 0,
                        // Reason 1, the pointer left, is for hover only.
                        3 => (2..=8).contains(&reason),
                        _ => false,
                    }
            }
            PointerValue::Drag {
                press_id,
                x,
                y,
                sequence,
                ..
            } => press_id > 0 && sequence > 0 && x <= 4096 && y <= 4096,
            PointerValue::Steps {
                place,
                vertical,
                horizontal,
                sequence,
            } => {
                place.is_full()
                    && sequence > 0
                    && (-16..=16).contains(&vertical)
                    && (-16..=16).contains(&horizontal)
                    && (vertical, horizontal) != (0, 0)
            }
        };
        require(valid, ShellFilePayloadError::Value)
    }

    pub fn encode(&self) -> Checked<Vec<u8>> {
        self.check()?;
        let (kind, size) = self.value.wire();
        let epoch = self.grant.connection_epoch;
        let mut b = put_header(kind, size, epoch, 0, self.journal_sequence);
        self.transaction.raw().put(&mut b);
        self.grant.put(&mut b);
        match self.value {
            PointerValue::Hover {
                over,
                reason,
                sequence,
            } => {
                over.unwrap_or(Place::NONE).put(&mut b);
                self.event_id.put(&mut b);
                (if over.is_some() { 1u16 } else { 2 }).put(&mut b);
                reason.put(&mut b);
                0u32.put(&mut b);
                sequence.put(&mut b);
            }
            PointerValue::Press { place, press_id } => {
                place.put(&mut b);
                self.event_id.put(&mut b);
                press_id.put(&mut b);
                0u64.put(&mut b);
            }
            PointerValue::PressEnd {
                press_id,
                outcome,
                reason,
            } => {
                self.event_id.put(&mut b);
                press_id.put(&mut b);
                outcome.put(&mut b);
                reason.put(&mut b);
                0u32.put(&mut b);
            }
            PointerValue::Drag {
                press_id,
                x,
                y,
                last,
                sequence,
            } => {
                self.event_id.put(&mut b);
                press_id.put(&mut b);
                x.put(&mut b);
                y.put(&mut b);
                u16::from(last).put(&mut b);
                0u16.put(&mut b);
                0u32.put(&mut b);
                sequence.put(&mut b);
            }
            PointerValue::Steps {
                place,
                vertical,
                horizontal,
                sequence,
            } => {
                place.put(&mut b);
                self.event_id.put(&mut b);
                vertical.put(&mut b);
                horizontal.put(&mut b);
                0u32.put(&mut b);
                sequence.put(&mut b);
            }
        }
        Ok(b)
    }

    pub fn decode(bytes: &[u8]) -> Checked<Self> {
        let c = &mut Cursor::new(bytes);
        let (kind, epoch, submission, journal_sequence) = take_header(c, bytes.len())?;
        let transaction = TransactionId::from_raw(u64::take(c)?);
        let grant = ContentGrant::take(c)?;
        require(
            submission == 0 && epoch == grant.connection_epoch,
            ShellFilePayloadError::Identity,
        )?;
        let (event_id, value);
        match kind {
            60 => {
                let place = Place::take(c)?;
                event_id = u64::take(c)?;
                let over = match u16::take(c)? {
                    1 => Some(place),
                    2 if place == Place::NONE => None,
                    _ => return Err(ShellFilePayloadError::Value),
                };
                let reason = u16::take(c)?;
                reserved::<u32>(c)?;
                value = PointerValue::Hover {
                    over,
                    reason,
                    sequence: u64::take(c)?,
                };
            }
            61 => {
                let place = Place::take(c)?;
                event_id = u64::take(c)?;
                let press_id = u64::take(c)?;
                reserved::<u64>(c)?;
                value = PointerValue::Press { place, press_id };
            }
            62 => {
                event_id = u64::take(c)?;
                value = PointerValue::PressEnd {
                    press_id: u64::take(c)?,
                    outcome: u16::take(c)?,
                    reason: u16::take(c)?,
                };
                reserved::<u32>(c)?;
            }
            63 => {
                event_id = u64::take(c)?;
                let press_id = u64::take(c)?;
                let (x, y) = (u32::take(c)?, u32::take(c)?);
                let last = match u16::take(c)? {
                    0 => false,
                    1 => true,
                    _ => return Err(ShellFilePayloadError::Value),
                };
                reserved::<u16>(c)?;
                reserved::<u32>(c)?;
                value = PointerValue::Drag {
                    press_id,
                    x,
                    y,
                    last,
                    sequence: u64::take(c)?,
                };
            }
            64 => {
                let place = Place::take(c)?;
                event_id = u64::take(c)?;
                let (vertical, horizontal) = (i16::take(c)?, i16::take(c)?);
                reserved::<u32>(c)?;
                value = PointerValue::Steps {
                    place,
                    vertical,
                    horizontal,
                    sequence: u64::take(c)?,
                };
            }
            _ => return Err(ShellFileCodecError::Kind.into()),
        }
        c.finish().map_err(ValueError::from)?;
        let event = Self {
            journal_sequence,
            transaction,
            grant,
            event_id,
            value,
        };
        event.check()?;
        Ok(event)
    }
}

/// The three kinds of record that a client acknowledges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u16)]
pub enum AckKind {
    Hover = 1,
    Drag = 2,
    Steps = 3,
}

/// Acknowledges every record of `kind` up to and including `sequence`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PointerAck {
    pub submission_id: u64,
    pub transaction: TransactionId,
    pub grant: ContentGrant,
    pub kind: AckKind,
    pub sequence: u64,
}

impl PointerAck {
    fn check(&self) -> Checked<()> {
        require(
            self.submission_id > 0
                && self.transaction.is_valid()
                && self.grant.connection_epoch > 0
                && self.grant.content_grant_epoch > 0
                && self.sequence > 0,
            ShellFilePayloadError::Identity,
        )
    }

    pub fn encode(&self) -> Checked<Vec<u8>> {
        self.check()?;
        let epoch = self.grant.connection_epoch;
        let mut b = put_header(ACK_KIND, ACK_BYTES, epoch, self.submission_id, 0);
        self.transaction.raw().put(&mut b);
        self.grant.put(&mut b);
        self.sequence.put(&mut b);
        (self.kind as u16).put(&mut b);
        0u16.put(&mut b);
        0u32.put(&mut b);
        Ok(b)
    }

    pub fn decode(bytes: &[u8]) -> Checked<Self> {
        let c = &mut Cursor::new(bytes);
        let (kind, epoch, submission_id, journal_sequence) = take_header(c, bytes.len())?;
        require(kind == ACK_KIND, ShellFileCodecError::Kind.into())?;
        let transaction = TransactionId::from_raw(u64::take(c)?);
        let grant = ContentGrant::take(c)?;
        require(
            journal_sequence == 0 && epoch == grant.connection_epoch,
            ShellFilePayloadError::Identity,
        )?;
        let sequence = u64::take(c)?;
        let kind = match u16::take(c)? {
            1 => AckKind::Hover,
            2 => AckKind::Drag,
            3 => AckKind::Steps,
            _ => return Err(ShellFilePayloadError::Value),
        };
        reserved::<u16>(c)?;
        reserved::<u32>(c)?;
        c.finish().map_err(ValueError::from)?;
        let ack = Self {
            submission_id,
            transaction,
            grant,
            kind,
            sequence,
        };
        ack.check()?;
        Ok(ack)
    }
}

/// `Action`, event 37. It may be of kind 4 when press is granted. That kind has
/// the fields and rules of kind 1, which the revision 19 codec checks.
pub fn encode_action(
    header: ShellFileHeader,
    limits: &Limits,
    transaction: TransactionId,
    action: &ContentAction,
) -> Checked<Vec<u8>> {
    let secondary = action.kind == ACTION_SECONDARY;
    require(
        !secondary || limits.press_granted,
        ShellFilePayloadError::Value,
    )?;
    let mut action = action.clone();
    if secondary {
        action.kind = 1;
    }
    let mut bytes = encode_shell_file_transaction(
        header,
        &ShellFileTransactionRecord {
            transaction,
            record: ShellContentRecord::Action(action),
        },
    )?;
    if secondary {
        bytes[ACTION_KIND_AT..ACTION_KIND_AT + 2].copy_from_slice(&ACTION_SECONDARY.to_le_bytes());
    }
    Ok(bytes)
}

pub fn decode_action(limits: &Limits, bytes: &[u8]) -> Checked<(TransactionId, ContentAction)> {
    let mut old = bytes.to_vec();
    let kind = old
        .get_mut(ACTION_KIND_AT..ACTION_KIND_AT + 2)
        .ok_or(ShellFileCodecError::Length)?;
    let secondary = *kind == ACTION_SECONDARY.to_le_bytes();
    if secondary {
        require(limits.press_granted, ShellFilePayloadError::Value)?;
        kind.copy_from_slice(&1u16.to_le_bytes());
    }
    let decoded = decode_shell_file_transaction(&old, ShellFileKind::Action)?;
    let ShellContentRecord::Action(mut action) = decoded.record else {
        return Err(ShellFileCodecError::Kind.into());
    };
    if secondary {
        action.kind = ACTION_SECONDARY;
    }
    Ok((decoded.transaction, action))
}

/// The values of a held press so far. A press that drags has no steps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DragValues {
    None,
    Some,
    Final,
    Steps,
}

/// What the client was told, for one connection.
///
/// Every pointer event and every `Action` goes through [`Self::event`] and
/// [`Self::action`] in journal order. An error is a record Session may not
/// send: close the connection. The state is then as before.
#[derive(Clone, Debug)]
pub struct PointerState {
    limits: Limits,
    grant: ContentGrant,
    last_event: u64,
    last_press: u64,
    /// By [`AckKind`], from hover on.
    received: [u64; 3],
    acknowledged: [u64; 3],
    hover: Option<Place>,
    press: Option<(Place, DragValues)>,
    /// Actions of kind 1, 2 and 4 that are neither answered nor cancelled.
    held: Vec<ContentAction>,
}

impl PointerState {
    pub fn new(limits: &Limits) -> Self {
        Self {
            limits: limits.clone(),
            grant: limits.base.grant,
            last_event: 0,
            last_press: 0,
            received: [0; 3],
            acknowledged: [0; 3],
            hover: None,
            press: None,
            held: Vec::new(),
        }
    }

    pub fn hover(&self) -> Option<Place> {
        self.hover
    }

    /// The target of the held press.
    pub fn press(&self) -> Option<Place> {
        self.press.map(|(place, _)| place)
    }

    pub fn event(&mut self, event: &PointerEvent) -> Checked<()> {
        event.check()?;
        require(
            event.grant == self.grant && event.event_id > self.last_event,
            ShellFilePayloadError::Identity,
        )?;
        let wrong = ShellFilePayloadError::Value;
        match event.value {
            PointerValue::Hover { over, sequence, .. } => {
                // A press keeps hover on its own target.
                require(
                    self.limits.hover_granted
                        && over
                            .zip(self.press())
                            .is_none_or(|(over, press)| same_target(&over, &press)),
                    wrong,
                )?;
                self.receive(AckKind::Hover, sequence)?;
                self.hover = over;
            }
            PointerValue::Press { place, press_id } => {
                require(
                    self.limits.press_granted
                        && self.press.is_none()
                        && press_id > self.last_press
                        && self.current(&place),
                    wrong,
                )?;
                self.last_press = press_id;
                self.press = Some((place, DragValues::None));
            }
            PointerValue::PressEnd {
                press_id, outcome, ..
            } => {
                // The final value comes before the end.
                require(
                    press_id == self.last_press
                        && self.press.is_some_and(|(place, values)| {
                            values != DragValues::Some && (outcome != 1 || self.current(&place))
                        }),
                    wrong,
                )?;
                self.press = None;
            }
            PointerValue::Drag {
                press_id,
                x,
                y,
                last,
                sequence,
            } => {
                let place = match self.press {
                    Some((place, DragValues::None | DragValues::Some)) => place,
                    _ => return Err(wrong),
                };
                require(
                    self.limits.drag_granted
                        && press_id == self.last_press
                        && x.max(y) <= self.limits.drag_axis_steps,
                    wrong,
                )?;
                self.receive(AckKind::Drag, sequence)?;
                let values = if last {
                    DragValues::Final
                } else {
                    DragValues::Some
                };
                self.press = Some((place, values));
            }
            PointerValue::Steps {
                place, sequence, ..
            } => {
                require(
                    self.limits.press_granted
                        && self.current(&place)
                        && self.press.is_none_or(|(press, values)| {
                            same_target(&press, &place)
                                && matches!(values, DragValues::None | DragValues::Steps)
                        }),
                    wrong,
                )?;
                self.receive(AckKind::Steps, sequence)?;
                if let Some((_, values)) = &mut self.press {
                    *values = DragValues::Steps;
                }
            }
        }
        self.last_event = event.event_id;
        Ok(())
    }

    /// An `Action` is held until it is answered or cancelled. Kind 3, a cancel,
    /// names a held one in every field but the reason, and gets no ack. False
    /// is a cancel that crossed with the answer: there is nothing to do.
    pub fn action(&mut self, action: &ContentAction) -> Checked<bool> {
        require(action.grant == self.grant, ShellFilePayloadError::Identity)?;
        if action.kind == 3 {
            // It repeats the event_id of its action and leaves last_event alone.
            require(
                action.event_id > 0 && action.event_id <= self.last_event,
                ShellFilePayloadError::Identity,
            )?;
            let Some(i) = self.held(action.event_id) else {
                return Ok(false);
            };
            let same = ContentAction {
                kind: action.kind,
                reason: action.reason,
                ..self.held[i].clone()
            };
            require(same == *action, ShellFilePayloadError::Identity)?;
            self.held.swap_remove(i);
            return Ok(true);
        }
        require(
            action.event_id > self.last_event,
            ShellFilePayloadError::Identity,
        )?;
        // Session keeps a place for each action until it is answered or
        // cancelled.
        require(
            matches!(action.kind, 1 | 2)
                || action.kind == ACTION_SECONDARY && self.limits.press_granted,
            ShellFilePayloadError::Value,
        )?;
        require(
            self.held.len() < self.limits.base.max_pending_actions as usize,
            ShellFilePayloadError::Value,
        )?;
        // A dismissal is not about the pointer.
        require(
            action.kind == 2 || self.current(&Place::of(action)),
            ShellFilePayloadError::Value,
        )?;
        self.held.push(action.clone());
        self.last_event = action.event_id;
        Ok(true)
    }

    /// Call this before sending an `ActionAck`: the action to acknowledge, or
    /// none when it is not held and no ack may be sent.
    pub fn answer(&mut self, event_id: u64) -> Option<ContentAction> {
        self.held(event_id).map(|i| self.held.swap_remove(i))
    }

    /// Before a record about a target, hover names it or nothing.
    fn current(&self, place: &Place) -> bool {
        self.hover.is_none_or(|hover| same_target(&hover, place))
    }

    fn held(&self, event_id: u64) -> Option<usize> {
        self.held.iter().position(|held| held.event_id == event_id)
    }

    /// An ack for every record of one kind so far, or none if none is owed. It
    /// counts as sent: keep it until it is. Call until it returns none.
    pub fn ack(&mut self, transaction: TransactionId, submission_id: u64) -> Option<PointerAck> {
        let kind = [AckKind::Hover, AckKind::Drag, AckKind::Steps]
            .into_iter()
            .find(|kind| self.received[index(*kind)] != self.acknowledged[index(*kind)])?;
        let sequence = self.received[index(kind)];
        self.acknowledged[index(kind)] = sequence;
        Some(PointerAck {
            submission_id,
            transaction,
            grant: self.grant,
            kind,
            sequence,
        })
    }

    /// A sequence counts from 1 in the order sent, so none is missing.
    fn receive(&mut self, kind: AckKind, sequence: u64) -> Checked<()> {
        let received = &mut self.received[index(kind)];
        require(sequence - 1 == *received, ShellFilePayloadError::Identity)?;
        *received = sequence;
        Ok(())
    }
}

/// A repaint may change the other fields of a place.
fn same_target(a: &Place, b: &Place) -> bool {
    a.output == b.output
        && a.allocation == b.allocation
        && a.target_id == b.target_id
        && a.target_generation == b.target_generation
}

fn index(kind: AckKind) -> usize {
    kind as usize - 1
}
