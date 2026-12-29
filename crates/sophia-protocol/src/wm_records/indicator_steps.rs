//! What one wheel step over an indicator runs, as the policy says it. Rows are
//! checked alone here; Engine checks them against the Projection's indicators.
use super::{PolicyRecordSection, PolicyRecordSectionRef};
use crate::wm_rows::PROJECTION_INDICATOR_RECORD_MAX;
use crate::{BinaryCodecError, OutputId, PolicyProjectionIndicatorStep, WmActionId};
use std::collections::BTreeSet;

pub const PROJECTION_INDICATOR_STEP_RECORD_KIND: u16 = 0xff0f;
pub const PROJECTION_INDICATOR_STEP_RECORD_LEN: usize = 32;

fn invalid() -> BinaryCodecError {
    BinaryCodecError::InvalidEnum {
        field: "projection_indicator_step",
        value: 0,
    }
}

pub fn encode_policy_indicator_steps_records(
    records: &[PolicyProjectionIndicatorStep],
) -> Result<Vec<PolicyRecordSection>, BinaryCodecError> {
    if records.len() > PROJECTION_INDICATOR_RECORD_MAX {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    let mut data = Vec::with_capacity(records.len() * PROJECTION_INDICATOR_STEP_RECORD_LEN);
    for r in records {
        if !r.output.is_valid()
            || r.indicator == 0
            || r.previous.is_none() && r.next.is_none()
            || [r.previous, r.next]
                .into_iter()
                .flatten()
                .any(|action| !action.is_valid())
            || !seen.insert((r.output, r.indicator))
        {
            return Err(invalid());
        }
        for value in [
            r.output.raw(),
            r.indicator,
            r.previous.map_or(0, WmActionId::raw),
            r.next.map_or(0, WmActionId::raw),
        ] {
            data.extend(value.to_le_bytes());
        }
    }
    Ok(if records.is_empty() {
        Vec::new()
    } else {
        vec![PolicyRecordSection {
            kind: PROJECTION_INDICATOR_STEP_RECORD_KIND,
            count: records.len() as u32,
            bytes: data,
        }]
    })
}

pub fn decode_policy_indicator_steps_records(
    sections: &[PolicyRecordSectionRef<'_>],
) -> Result<Vec<PolicyProjectionIndicatorStep>, BinaryCodecError> {
    let mut records = Vec::new();
    for c in sections
        .iter()
        .filter(|c| c.kind == PROJECTION_INDICATOR_STEP_RECORD_KIND)
    {
        if c.count == 0
            || c.count as usize > PROJECTION_INDICATOR_RECORD_MAX.saturating_sub(records.len())
            || c.bytes.len() != c.count as usize * PROJECTION_INDICATOR_STEP_RECORD_LEN
        {
            return Err(invalid());
        }
        for b in c
            .bytes
            .as_chunks::<PROJECTION_INDICATOR_STEP_RECORD_LEN>()
            .0
        {
            let read = |i| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
            let action = |i| (read(i) != 0).then(|| WmActionId::from_raw(read(i)));
            records.push(PolicyProjectionIndicatorStep {
                output: OutputId::from_raw(read(0)),
                indicator: read(8),
                previous: action(16),
                next: action(24),
            });
        }
    }
    encode_policy_indicator_steps_records(&records)?;
    Ok(records)
}
