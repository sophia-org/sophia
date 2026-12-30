use super::*;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 7,
};

#[test]
fn signed_request_layouts_reject_both_embedded_images() {
    let mut counts = [0, 0];
    for row in include_str!("../../../../spec/golden/sophia-shell-transfer-frames-v1.tsv")
        .lines()
        .skip(1)
    {
        let mut fields = row.split('\t');
        let allow = match fields.next().unwrap() {
            "allow" => true,
            "refuse" => false,
            _ => panic!("bad disposition"),
        };
        let name = fields.next().unwrap();
        let kind = fields.next().unwrap().parse::<u16>().unwrap();
        let hex = fields.next().unwrap();
        assert!(fields.next().is_none());
        let bytes: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let h = decode_shell_file_record_at_revision(&bytes, ShellFileClass::Candidate, 13)
            .unwrap()
            .header;
        let value = decode_shell_frame_record(&bytes, ShellFileClass::Candidate, 13, 8192).unwrap();
        assert_eq!(h.kind as u16, kind);
        let result = encode(h, &value);
        assert_eq!(result.is_ok(), allow, "{name}");
        if allow {
            assert_eq!(result.unwrap(), bytes);
        }
        counts[usize::from(allow)] += 1;
    }
    assert_eq!(counts, [2, 4]);
}

#[test]
fn exactly_one_predecessor_and_no_new_source() {
    for n in [1, 2] {
        let record = commit(GRANT, n);
        let h = header(7, n + 3, record.kind());
        let bytes = encode(h, &record).unwrap();
        assert_eq!(
            decode_shell_frame_record(&bytes, ShellFileClass::Candidate, 13, 8192).unwrap(),
            record
        );
        assert!(encode(ShellFileHeader { sequence: 1, ..h }, &record).is_err());
        let ShellFrameRecord::Commit(c) = record else {
            unreachable!()
        };
        assert!(c.image.is_none());
        assert_eq!(c.transaction.raw(), 1_000_003 + n);
        assert_eq!(c.candidate.placements[0].resource, resource(n));
        assert_eq!(
            c.retire,
            (n == 2).then(|| ShellFrameRetire {
                transaction: tx(6),
                resource: resource(1)
            })
        );
    }
}

fn event(r: ShellFrameRecord) -> Vec<u8> {
    encode_shell_frame_record(
        ShellFileHeader {
            kind: r.kind(),
            connection_epoch: 7,
            submission_id: 0,
            sequence: 10,
        },
        &r,
        13,
    )
    .unwrap()
}

#[test]
fn notices_match_the_stream_and_phase() {
    let k = key(GRANT);
    let opened = event(ShellFrameRecord::Opened {
        transaction: tx(3),
        key: k,
        ttl_millis: 100,
    });
    assert!(Notice::Opened.matches(GRANT, &opened).unwrap());
    let closed = |id| {
        event(ShellFrameRecord::Closed {
            transaction: tx(id),
            key: k,
            reason: 11,
        })
    };
    assert!(Notice::Closed.matches(GRANT, &closed(7)).unwrap());
    assert!(!Notice::Closed.matches(GRANT, &closed(3)).unwrap());
    let outcome = |kind, stream_id, credit_expires_msec| {
        event(ShellFrameRecord::Outcome {
            transaction: tx(4),
            stream_id,
            allocation: ALLOCATION,
            facts_generation: 1,
            credit_expires_msec,
            outcome: ContentCandidateOutcome {
                grant: GRANT,
                output: OUTPUT,
                candidate_generation: 1,
                kind,
                reason: if kind > 2 { 11 } else { 0 },
                presentation_epoch: u64::from(kind == 2),
                work_area_generation: 1,
                wm_commit_generation: 1,
            },
        })
    };
    let prepared = outcome(1, 1, 0);
    let presented = outcome(2, 1, 99);
    assert!(Notice::Prepared(1).matches(GRANT, &prepared).unwrap());
    assert!(!Notice::Prepared(1).matches(GRANT, &presented).unwrap());
    assert!(Notice::Presented(1).matches(GRANT, &presented).unwrap());
    assert!(!Notice::Presented(2).matches(GRANT, &presented).unwrap());
    for (notice, bytes) in [
        (Notice::Prepared(1), &prepared),
        (Notice::Presented(1), &presented),
    ] {
        // FrameOutcome body offsets for reason, epoch and both generations.
        for offset in [50, 52, 60, 68] {
            let mut bad = bytes.clone();
            bad[SHELL_FILE_HEADER_BYTES + offset] ^= 1;
            assert!(
                !matches!(notice.matches(GRANT, &bad), Ok(true)),
                "accepted changed field at offset {offset}"
            );
        }
    }
    for bad in [
        prepared,
        outcome(3, 1, 99),
        outcome(2, 2, 99),
        outcome(2, 1, 0),
        closed(3),
    ] {
        assert!(!Notice::Presented(1).matches(GRANT, &bad).unwrap());
    }
}

#[test]
fn predecessor_must_be_retired_before_return() {
    let released = |id, n| {
        encode_shell_file_resource_released(
            ShellFileHeader {
                kind: ShellFileKind::ResourceReleased,
                connection_epoch: 7,
                submission_id: 0,
                sequence: 12,
            },
            &transaction(
                id,
                ShellContentRecord::ResourceReleased(ContentResourceReleased {
                    grant: GRANT,
                    resource: resource(n),
                    reason: 0,
                }),
            ),
        )
        .unwrap()
    };
    let mode = Mode::RetainedPair;
    assert!(mode.check_return(GRANT, 1, 0, &released(6, 1)).is_err());
    assert!(mode.check_return(GRANT, 1, 1, &released(3, 1)).is_err());
    assert!(mode.check_return(GRANT, 1, 1, &released(6, 2)).is_err());
    mode.check_return(GRANT, 1, 1, &released(6, 1)).unwrap();
    assert!(mode.check_return(GRANT, 2, 1, &released(6, 2)).is_err());
}
