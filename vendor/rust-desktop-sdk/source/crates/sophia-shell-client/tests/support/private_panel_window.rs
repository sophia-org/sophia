//! Independent application and panel bindings for the same full-image codec.
use super::*;

fn window() -> Binding {
    Binding {
        prefix: SP1.prefix,
        grant: ContentGrant {
            connection_epoch: 41,
            content_grant_epoch: 42,
        },
        channel: 43,
        allocation: ContentAllocationId {
            id: 7,
            generation: 1,
        },
        output: ContentOutputId {
            id: 43,
            generation: 42,
        },
        width: 1920,
        height: 512,
    }
}

const IMAGE: ContentResourceId = ContentResourceId {
    id: 1,
    generation: 2,
};

#[test]
fn window_and_panel_match_only_their_own_full_records() {
    let window = window();
    let upload = window.frame(2, IMAGE);
    let bar = panel_binding(
        SP1,
        ContentGrant {
            connection_epoch: 41,
            content_grant_epoch: 41,
        },
    );
    let panel = bar.frame(1, resource(1));
    let mut windows = include_str!("../../../../spec/golden/sophia-window-pull-v1.tsv").lines();
    let mut bars = include_str!("../../../../spec/golden/sophia-shell-pull-v1.tsv").lines();
    for (kind, app, shell) in [
        ("SP1D", window.discovery(1), bar.discovery(1)),
        ("SP1O", upload.offer(4), panel.offer(1)),
        ("SP1Q", upload.request(4), panel.request(9)),
        ("SP1R", upload.release(6), panel.release(11)),
    ] {
        let read = |line: &str| {
            let (tag, hex) = line.split_once('\t').unwrap();
            assert_eq!(tag, kind);
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect::<Vec<_>>()
        };
        let a = read(windows.next().unwrap());
        let s = read(bars.next().unwrap());
        assert_eq!(a, app);
        assert_eq!(s, shell);
        assert_ne!(a, shell);
        assert_ne!(s, app);
        let (expect, sequence) = match kind {
            "SP1Q" => (Expect::Request(1), 9),
            "SP1R" => (Expect::Release(1), 11),
            _ => continue,
        };
        expect.verify(SP1, bar.grant, sequence, &s).unwrap();
        assert!(expect.verify(SP1, bar.grant, sequence, &a).is_err());
        let mut rebound = s;
        rebound[24..32].copy_from_slice(&window.channel.to_le_bytes());
        assert!(expect.verify(SP1, bar.grant, sequence, &rebound).is_err());
    }
    assert!(windows.next().is_none() && bars.next().is_none());
    assert_ne!(upload.offer(1), upload.offer(4));
    assert_ne!(window.frame(2, resource(2)).request(4), upload.request(4));
    assert_ne!(
        Binding {
            channel: 44,
            ..window
        }
        .frame(2, IMAGE)
        .release(6),
        upload.release(6)
    );
}

#[test]
fn window_status_binds_the_event_and_the_resource() {
    let binding = window();
    let frame = binding.frame(2, IMAGE);
    let status = encode_shell_file_resource_status(
        ShellFileHeader {
            kind: ShellFileKind::ResourceStatus,
            connection_epoch: 41,
            submission_id: 0,
            sequence: 5,
        },
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(2),
            record: ShellContentRecord::ResourceStatus(ContentResourceStatus {
                grant: binding.grant,
                resource: IMAGE,
                status: 2,
                reason: 0,
                next_ordinal: 0,
                admitted_bytes: 3_932_160,
            }),
        },
    )
    .unwrap();
    assert_eq!(status.len(), 88);
    assert!(frame.accepted(5, &status).unwrap());
    assert!(!frame.accepted(4, &status).unwrap());
    assert!(
        !panel_binding(SP1, binding.grant)
            .frame(2, IMAGE)
            .accepted(5, &status)
            .unwrap()
    );
    assert!(frame.accepted(5, &frame.release(5)).is_err());
    for i in 0..status.len() {
        let mut changed = status.clone();
        changed[i] ^= 1;
        assert!(
            !matches!(frame.accepted(5, &changed), Ok(true)),
            "status byte {i}"
        );
    }
}
