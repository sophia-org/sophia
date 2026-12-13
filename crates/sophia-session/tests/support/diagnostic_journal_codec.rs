#![cfg(test)]

use super::*;

#[test]
fn closed_prefix_distinguishes_truncated_frames_from_malformed_frames() {
    let first = [0x10, 7, 1, 1, 1, b's', b'o', b'p', b'h', b'i', b'a', b'_'];
    let second = [0x13, 6, 2, 1, 1, 0, 1, 2, 3, 4, 5];
    let canonical = b"1\t1\t1\tsophia_\n";
    assert_eq!(decode_segment(&first).unwrap(), canonical);
    for end in 1..second.len() {
        let raw = [&first[..], &second[..end]].concat();
        assert!(decode_segment(&raw).is_err());
        assert_eq!(
            decode_segment_prefix(&raw).unwrap(),
            (canonical.to_vec(), true)
        );
    }
    for bad in [
        vec![0x20],
        vec![0x13, 1],
        vec![0x13, 6, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        vec![0x13, 6, 2, 0, 0, 0x80, 0],
        vec![0x13, 9, 2, 0, 0, 0, 1, 2, 3, 4, 5],
        vec![0x12, 8, 2, 0, 0, 0, 1, 2, 3, 4, 3],
        vec![0x10, 7, 2, 0, 0, b'x'],
        vec![
            0x10, 8, 2, 0, 0, b's', b'o', b'p', b'h', b'i', b'a', b'_', b'\n',
        ],
        [vec![0x10], vec![0x80; 9], vec![2]].concat(),
    ] {
        let raw = [&first[..], &bad].concat();
        assert_eq!(
            decode_segment_prefix(&raw).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[cfg(feature = "native-session")]
#[test]
fn each_flag_and_extreme_numeric_value_round_trips_against_the_source_display() {
    use sophia_backend_live::NativePanelEvidence::{Binding, Completion};
    let stamp = Stamp {
        utc_msec: u64::MAX,
        boot_msec: 127,
    };
    let mut input = vec![Binding {
        connection_epoch: u64::MAX,
        content_grant_epoch: 0,
        output: 128,
        candidate_generation: 16_384,
        native_owner: 63,
        native_frame: 1,
        head: 9,
        target_generation: 7,
        heads: usize::MAX,
        mode_refresh_millihz: u32::MAX,
    }];
    for flags in 0..8 {
        input.push(Completion {
            output: 0,
            native_owner: u64::MAX,
            native_frame: 128,
            heads: usize::MAX,
            monotonic_usec: 0,
            kernel_timestamp: flags & 1 != 0,
            missing_kernel_timestamp: flags & 2 != 0,
            drm_timestamp_monotonic: flags & 4 != 0,
        });
    }
    for original in input {
        let panel = Panel::from_native(&original);
        let body = Body::Panel(&panel);
        let text = format!("129\t{}\t127\t{original}\n", u64::MAX);
        let mut encoded = Vec::new();
        body.encode(&mut encoded, 129, stamp);
        assert_eq!(body.entry_len(129, stamp), text.len());
        assert_eq!(decode_segment(&encoded).unwrap(), text.as_bytes());
        assert!(encoded.len() <= text.len());
    }
}

#[cfg(feature = "native-session")]
#[test]
fn compressed_input_cannot_expand_past_the_logical_segment_limit() {
    let panel = Panel::Binding([0; 10]);
    let stamp = Stamp {
        utc_msec: 0,
        boot_msec: 0,
    };
    let mut input = Vec::new();
    let mut logical = 0usize;
    for seq in 1.. {
        let body = Body::Panel(&panel);
        body.encode(&mut input, seq, stamp);
        logical += body.entry_len(seq, stamp);
        if logical as u64 > SEGMENT_LIMIT {
            break;
        }
    }
    assert!(input.len() < SEGMENT_LIMIT as usize);
    assert_eq!(
        decode_segment(&input).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}
