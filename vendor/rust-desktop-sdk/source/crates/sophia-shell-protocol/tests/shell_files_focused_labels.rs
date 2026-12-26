//! The `FocusedLabels` object (t043): exact bytes, every refusal, and that
//! only revision 10 knows the kind.
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::*;

const HEADER: ShellFileHeader = ShellFileHeader {
    kind: ShellFileKind::FocusedLabels,
    connection_epoch: 3,
    submission_id: 0,
    sequence: 0,
};
/// Where the first row starts in a whole record.
const ROW: usize = 64;

fn label(output: u64, text: Option<(&str, bool)>) -> ShellFocusedLabel {
    ShellFocusedLabel {
        output: OutputId::from_raw(output),
        output_generation: 9,
        label: text.map(|(text, redacted)| DisplayLabel {
            text: text.into(),
            redacted,
        }),
    }
}

fn value(labels: Vec<ShellFocusedLabel>) -> ShellFileFocusedLabels {
    ShellFileFocusedLabels {
        transaction: TransactionId::from_raw(4),
        labels: ShellFocusedLabels {
            connection_epoch: 3,
            generation: 5,
            labels,
        },
    }
}

fn encode(value: &ShellFileFocusedLabels) -> Result<Vec<u8>, ShellFilePayloadError> {
    encode_shell_file_focused_labels(HEADER, value)
}

/// Written out by hand from the KDL, so neither codec half vouches for the other.
fn set_bytes() -> Vec<u8> {
    let mut bytes = vec![0; ROW + 2 * 152];
    let mut put = |at: usize, field: &[u8]| bytes[at..at + field.len()].copy_from_slice(field);
    put(0, &[0x70, 1, 0, 0, 1, 0, 8, 0, 3]); // 368 bytes, API 1, kind 8, epoch 3
    put(32, &[4]); // transaction
    put(40, &[3]); // connection epoch
    put(48, &[5]); // generation
    put(56, &[2]); // rows
    put(ROW, &[7]); // output
    put(ROW + 8, &[9]); // output generation
    put(ROW + 16, &[1, 0, 1, 0]); // present, redacted
    put(ROW + 20, &[5, 0, 0, 0]); // length, reserved
    put(ROW + 24, "caf\u{e9}".as_bytes());
    put(ROW + 152, &[8]);
    put(ROW + 160, &[9]);
    bytes
}

#[test]
fn a_set_and_a_clear_have_exact_bytes() {
    let set = value(vec![label(7, Some(("caf\u{e9}", true))), label(8, None)]);
    assert_eq!(encode(&set).unwrap(), set_bytes());
    assert_eq!(decode_shell_file_focused_labels(&set_bytes()).unwrap(), set);

    let clear = value(vec![]);
    let mut bytes = set_bytes()[..ROW].to_vec();
    bytes[..2].copy_from_slice(&[64, 0]);
    bytes[56] = 0;
    assert_eq!(encode(&clear).unwrap(), bytes);
    assert_eq!(decode_shell_file_focused_labels(&bytes).unwrap(), clear);
}

#[test]
fn the_largest_object_fits_and_one_more_row_does_not() {
    let text = "x".repeat(MAX_CHROME_LABEL_LEN);
    let mut rows: Vec<_> = (1..=16).map(|id| label(id, Some((&text, false)))).collect();
    let bytes = encode(&value(rows.clone())).unwrap();
    assert_eq!(bytes.len(), 2496);
    assert!(bytes.len() <= SHELL_FILE_FOCUSED_LABELS_MAX_BYTES);
    assert_eq!(
        decode_shell_file_focused_labels(&bytes).unwrap(),
        value(rows.clone())
    );
    rows.push(label(17, None));
    assert!(encode(&value(rows)).is_err());
}

#[test]
fn the_encoder_refuses_what_a_reader_would() {
    let long = "x".repeat(MAX_CHROME_LABEL_LEN + 1);
    let mut refused: Vec<_> = ["", "a\nb", "a\u{202e}b", &long]
        .map(|text| value(vec![label(7, Some((text, false)))]))
        .into();
    refused.push(value(vec![label(7, None), label(7, None)]));
    refused.push(value(vec![label(0, None)]));
    let mut other = value(vec![label(7, None)]);
    other.labels.labels[0].output_generation = 0;
    refused.push(other);
    for change in [
        |v: &mut ShellFileFocusedLabels| v.transaction = TransactionId::INVALID,
        |v: &mut ShellFileFocusedLabels| v.labels.generation = 0,
        |v: &mut ShellFileFocusedLabels| v.labels.connection_epoch = 2,
    ] {
        let mut other = value(vec![]);
        change(&mut other);
        refused.push(other);
    }
    for value in refused {
        assert!(encode(&value).is_err(), "{value:?}");
    }
}

#[test]
fn the_decoder_refuses_every_malformed_field() {
    // Offset, replacement byte.
    for (at, byte) in [
        (6, 4),   // another object kind
        (32, 0),  // transaction
        (40, 2),  // epoch differs from the header's
        (48, 0),  // generation
        (56, 1),  // fewer rows than bytes
        (56, 3),  // more rows than bytes
        (56, 17), // over the row limit
        (58, 1),  // reserved, both halves
        (63, 1),
        (ROW, 0),      // output
        (ROW, 8),      // the same output twice
        (ROW + 8, 0),  // output generation
        (ROW + 16, 0), // absent, but redacted and with text
        (ROW + 16, 2), // not a boolean
        (ROW + 18, 2),
        (ROW + 20, 0),       // present but empty
        (ROW + 20, 4),       // splits a character and leaves text past the length
        (ROW + 20, 129),     // over the text limit
        (ROW + 22, 1),       // text reserved
        (ROW + 24, 7),       // control character
        (ROW + 151, 1),      // padding
        (ROW + 152 + 18, 1), // absent but redacted
        (ROW + 152 + 20, 1), // absent with a length
    ] {
        let mut bytes = set_bytes();
        bytes[at] = byte;
        assert!(
            decode_shell_file_focused_labels(&bytes).is_err(),
            "byte {at} = {byte}"
        );
    }
    for size in 0..set_bytes().len() {
        let mut bytes = set_bytes()[..size].to_vec();
        if size >= 4 {
            bytes[..4].copy_from_slice(&(size as u32).to_le_bytes());
        }
        assert!(decode_shell_file_focused_labels(&bytes).is_err(), "{size}");
    }
    let mut bytes = set_bytes();
    bytes.resize(SHELL_FILE_FOCUSED_LABELS_MAX_BYTES + 1, 0);
    let size = bytes.len() as u32;
    bytes[..4].copy_from_slice(&size.to_le_bytes());
    assert_eq!(
        decode_shell_file_focused_labels(&bytes),
        Err(ShellFileCodecError::Length.into())
    );
}

#[test]
fn only_revision_10_carries_or_announces_the_labels() {
    let published = ShellFileObjectPublished {
        object: ShellFileKind::FocusedLabels,
        generation: 5,
        qid: 6,
    };
    let event = ShellFileHeader {
        kind: ShellFileKind::ObjectPublished,
        sequence: 1,
        ..HEADER
    };
    let body = encode_shell_file_object_published_body_at_revision(published, 10).unwrap();
    assert_eq!(body[..8], [8, 0, 0, 0, 0, 0, 0, 0]);
    let announcement = encode_shell_file_record(event, &body).unwrap();
    let record = set_bytes();
    for revision in (1..=10).chain([13]) {
        let known = revision == 10;
        assert_eq!(
            decode_shell_file_record_at_revision(&record, ShellFileClass::Object, revision).is_ok(),
            known,
            "revision {revision}"
        );
        assert_eq!(
            encode_shell_file_record_at_revision(HEADER, &record[32..], revision).is_ok(),
            known,
            "revision {revision}"
        );
        assert_eq!(
            decode_shell_file_object_published_at_revision(&announcement, revision).ok(),
            known.then_some(published),
            "revision {revision}"
        );
        assert_eq!(
            encode_shell_file_object_published_body_at_revision(published, revision).is_ok(),
            known,
            "revision {revision}"
        );
        // Newer revisions still announce the older objects, never image ones.
        for (object, ok) in [
            (ShellFileKind::Outputs, true),
            (ShellFileKind::ImageLimits, false),
            (ShellFileKind::ImageFormats, false),
            (ShellFileKind::Negotiated, false),
        ] {
            let value = ShellFileObjectPublished {
                object,
                ..published
            };
            assert_eq!(
                encode_shell_file_object_published_body_at_revision(value, revision).is_ok(),
                ok,
                "{object:?} at {revision}"
            );
        }
    }
    assert!(encode_shell_file_object_published_body(published).is_err());
    assert!(decode_shell_file_object_published(&announcement).is_err());
}
