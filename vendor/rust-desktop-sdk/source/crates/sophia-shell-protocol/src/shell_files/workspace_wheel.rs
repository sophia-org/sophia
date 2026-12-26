//! The `WheelSteps` event and the `IndicatorStep` candidate, which only
//! revision 10 carries.
use super::codec::u64_at;
use super::payload::*;
use super::*;
use crate::byte_cursor::Cursor;
use crate::shell::encoding::{ValueError, Wire, reserved as reserved_field};
use crate::*;

const REVISION: u16 = 10;
const WHEEL_STEPS_BYTES: usize = 120;
const INDICATOR_STEP_BYTES: usize = 40;

/// One wheel event under its transaction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellFileWheelSteps {
    pub transaction: TransactionId,
    pub steps: ShellWheelSteps,
}

/// One step request under its transaction, which its outcome repeats.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellFileIndicatorStep {
    pub transaction: TransactionId,
    pub step: ShellIndicatorStep,
}

impl Wire for ShellWheelSteps {
    fn put(&self, bytes: &mut impl crate::shell::encoding::ByteSink) {
        self.grant.put(bytes);
        self.output.put(bytes);
        self.candidate_generation.put(bytes);
        self.presentation_epoch.put(bytes);
        self.interaction_generation.put(bytes);
        self.allocation.put(bytes);
        self.target_id.put(bytes);
        self.target_generation.put(bytes);
        self.action_id.put(bytes);
        self.event_id.put(bytes);
        self.steps.put(bytes);
        0u16.put(bytes);
        0u32.put(bytes);
    }
    fn take(cursor: &mut Cursor<'_>) -> Result<Self, ValueError> {
        let value = Self {
            grant: ContentGrant::take(cursor)?,
            output: ContentOutputId::take(cursor)?,
            candidate_generation: u64::take(cursor)?,
            presentation_epoch: u64::take(cursor)?,
            interaction_generation: u64::take(cursor)?,
            allocation: ContentAllocationId::take(cursor)?,
            target_id: u64::take(cursor)?,
            target_generation: u64::take(cursor)?,
            action_id: u64::take(cursor)?,
            event_id: u64::take(cursor)?,
            steps: i16::take(cursor)?,
        };
        reserved_field::<u16>(cursor)?;
        reserved_field::<u32>(cursor)?;
        Ok(value)
    }
}

fn check_wheel_steps(value: &ShellFileWheelSteps) -> Result<(), ShellFilePayloadError> {
    let v = &value.steps;
    if !value.transaction.is_valid()
        || [
            v.grant.connection_epoch,
            v.grant.content_grant_epoch,
            v.output.id,
            v.output.generation,
            v.candidate_generation,
            v.presentation_epoch,
            v.interaction_generation,
            v.allocation.id,
            v.allocation.generation,
            v.target_id,
            v.target_generation,
            v.action_id,
            v.event_id,
        ]
        .contains(&0)
    {
        return Err(ShellFilePayloadError::Identity);
    }
    if v.steps == 0 || v.steps.unsigned_abs() > SOPHIA_SHELL_MAX_WHEEL_STEPS.unsigned_abs() {
        return Err(ShellFilePayloadError::Value);
    }
    Ok(())
}

pub fn encode_shell_file_wheel_steps(
    header: ShellFileHeader,
    value: &ShellFileWheelSteps,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::WheelSteps)?;
    same_epoch(header, value.steps.grant.connection_epoch)?;
    let body = encode_shell_file_wheel_steps_body(value)?;
    Ok(encode_shell_file_record_at_revision(
        header, &body, REVISION,
    )?)
}

pub fn encode_shell_file_wheel_steps_body(
    value: &ShellFileWheelSteps,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    check_wheel_steps(value)?;
    let mut body = Vec::with_capacity(WHEEL_STEPS_BYTES);
    body.extend(value.transaction.raw().to_le_bytes());
    value.steps.put(&mut body);
    Ok(body)
}

pub fn decode_shell_file_wheel_steps(
    bytes: &[u8],
) -> Result<ShellFileWheelSteps, ShellFilePayloadError> {
    let r = decode_shell_file_record_at_revision(bytes, ShellFileClass::Event, REVISION)?;
    header_kind(r.header, ShellFileKind::WheelSteps)?;
    if r.body.len() != WHEEL_STEPS_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    let value = ShellFileWheelSteps {
        transaction: TransactionId::from_raw(u64_at(r.body, 0)?),
        steps: ShellWheelSteps::take(&mut Cursor::new(&r.body[8..]))?,
    };
    check_wheel_steps(&value)?;
    same_epoch(r.header, value.steps.grant.connection_epoch)?;
    Ok(value)
}

fn check_indicator_step(value: &ShellFileIndicatorStep) -> Result<(), ShellFilePayloadError> {
    let v = &value.step;
    if !value.transaction.is_valid()
        || [
            v.grant.connection_epoch,
            v.grant.content_grant_epoch,
            v.event_id,
            v.snapshot_generation,
        ]
        .contains(&0)
    {
        return Err(ShellFilePayloadError::Identity);
    }
    Ok(())
}

pub fn encode_shell_file_indicator_step(
    header: ShellFileHeader,
    value: &ShellFileIndicatorStep,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    header_kind(header, ShellFileKind::IndicatorStep)?;
    same_epoch(header, value.step.grant.connection_epoch)?;
    let body = encode_shell_file_indicator_step_body(value)?;
    Ok(encode_shell_file_record_at_revision(
        header, &body, REVISION,
    )?)
}

pub fn encode_shell_file_indicator_step_body(
    value: &ShellFileIndicatorStep,
) -> Result<Vec<u8>, ShellFilePayloadError> {
    check_indicator_step(value)?;
    let mut body = Vec::with_capacity(INDICATOR_STEP_BYTES);
    body.extend(value.transaction.raw().to_le_bytes());
    value.step.grant.put(&mut body);
    value.step.event_id.put(&mut body);
    value.step.snapshot_generation.put(&mut body);
    Ok(body)
}

pub fn decode_shell_file_indicator_step(
    bytes: &[u8],
) -> Result<ShellFileIndicatorStep, ShellFilePayloadError> {
    let r = decode_shell_file_record_at_revision(bytes, ShellFileClass::Candidate, REVISION)?;
    header_kind(r.header, ShellFileKind::IndicatorStep)?;
    if r.body.len() != INDICATOR_STEP_BYTES {
        return Err(ShellFileCodecError::Length.into());
    }
    let mut cursor = Cursor::new(&r.body[8..]);
    let value = ShellFileIndicatorStep {
        transaction: TransactionId::from_raw(u64_at(r.body, 0)?),
        step: ShellIndicatorStep {
            grant: ContentGrant::take(&mut cursor)?,
            event_id: u64::take(&mut cursor)?,
            snapshot_generation: u64::take(&mut cursor)?,
        },
    };
    check_indicator_step(&value)?;
    same_epoch(r.header, value.step.grant.connection_epoch)?;
    Ok(value)
}
