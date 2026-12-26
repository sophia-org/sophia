//! Indicator step rows (t040): exact bytes, every refusal, and the capability
//! gate that keeps other connections unchanged.
use sophia_wm_protocol::wm_files::*;
use sophia_wm_protocol::*;

#[path = "support/policy_record_fixture.rs"]
#[allow(dead_code)]
mod fixture;

const STEPS: u64 = SOPHIA_WM_CAPABILITY_INDICATOR_STEPS;
const NEEDED: u64 = STEPS
    | SOPHIA_WM_CAPABILITY_ACTIONS
    | SOPHIA_WM_CAPABILITY_INDICATORS
    | SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS;

fn step(output: u64, indicator: u64, previous: u64, next: u64) -> PolicyProjectionIndicatorStep {
    let action = |raw| (raw != 0).then(|| WmActionId::from_raw(raw));
    PolicyProjectionIndicatorStep {
        output: OutputId::from_raw(output),
        indicator,
        previous: action(previous),
        next: action(next),
    }
}

fn header() -> WmFileHeader {
    WmFileHeader {
        kind: WmFileKind::Projection,
        connection_epoch: 2,
        submission_id: 3,
        sequence: 0,
    }
}

/// A Projection with only indicators, their steps and one empty output.
fn proposal(steps: Vec<PolicyProjectionIndicatorStep>) -> PolicyProjectionProposal {
    PolicyProjectionProposal {
        outputs: vec![PolicyOutputProjection {
            output: OutputId::from_raw(1),
            placements: vec![],
            focus: None,
        }],
        indicator_steps: steps,
        tab_groups: vec![],
        translation_groups: vec![],
        launch_contexts: vec![],
        output_launch_contexts: vec![],
        presentation: None,
        ..fixture::proposal()
    }
}

fn section(count: u32, bytes: &[u8]) -> PolicyRecordSectionRef<'_> {
    PolicyRecordSectionRef {
        kind: PROJECTION_INDICATOR_STEP_RECORD_KIND,
        count,
        bytes,
    }
}

#[test]
fn rows_have_exact_bytes_and_keep_their_order() {
    let steps = [step(1, 9, 4, 0), step(1, 8, 0, 5), step(2, 9, 6, 7)];
    let sections = encode_policy_indicator_steps_records(&steps).unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!((sections[0].kind, sections[0].count), (65295, 3));
    let words: Vec<u8> = [1u64, 9, 4, 0, 1, 8, 0, 5, 2, 9, 6, 7]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect();
    assert_eq!(sections[0].bytes, words);
    assert_eq!(
        decode_policy_indicator_steps_records(&[section(3, &words)]).unwrap(),
        steps
    );
    assert!(
        encode_policy_indicator_steps_records(&[])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_row_must_name_one_indicator_and_a_step_once() {
    let full: Vec<_> = (1..=256).map(|id| step(1, id, 0, 5)).collect();
    assert!(encode_policy_indicator_steps_records(&full).is_ok());
    let mut over = full.clone();
    over.push(step(1, 257, 0, 5));
    for refused in [
        vec![step(0, 9, 4, 5)],
        vec![step(1, 0, 4, 5)],
        vec![step(1, 9, 0, 0)],
        vec![step(1, 9, 4, 0), step(1, 9, 0, 5)],
        over,
    ] {
        assert!(encode_policy_indicator_steps_records(&refused).is_err());
        let words: Vec<u8> = refused
            .iter()
            .flat_map(|r| {
                [
                    r.output.raw(),
                    r.indicator,
                    r.previous.map_or(0, WmActionId::raw),
                    r.next.map_or(0, WmActionId::raw),
                ]
            })
            .flat_map(u64::to_le_bytes)
            .collect();
        let count = refused.len() as u32;
        assert!(decode_policy_indicator_steps_records(&[section(count, &words)]).is_err());
    }
    let row = [1u8; 33];
    for (count, size) in [(0, 0), (1, 31), (1, 33), (2, 32)] {
        assert!(decode_policy_indicator_steps_records(&[section(count, &row[..size])]).is_err());
    }
}

#[test]
fn the_rows_need_their_capability_and_all_it_depends_on() {
    let with = proposal(vec![step(1, 1, 0, 5)]);
    let bytes = encode_wm_file_projection(header(), &with, NEEDED).unwrap();
    assert_eq!(decode_wm_file_projection(&bytes, NEEDED).unwrap(), with);
    for missing in [
        STEPS,
        SOPHIA_WM_CAPABILITY_ACTIONS,
        SOPHIA_WM_CAPABILITY_INDICATORS,
        SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS,
    ] {
        let capabilities = NEEDED & !missing;
        assert!(encode_wm_file_projection(header(), &with, capabilities).is_err());
        assert!(decode_wm_file_projection(&bytes, capabilities).is_err());
    }
}

#[test]
fn a_projection_without_steps_has_the_same_bytes_either_way() {
    let without = proposal(vec![]);
    let bytes = encode_wm_file_projection(header(), &without, NEEDED).unwrap();
    assert_eq!(
        encode_wm_file_projection(header(), &without, NEEDED & !STEPS).unwrap(),
        bytes
    );
    let kind = PROJECTION_INDICATOR_STEP_RECORD_KIND.to_le_bytes();
    assert!(!bytes.windows(2).any(|window| window == kind));
}
