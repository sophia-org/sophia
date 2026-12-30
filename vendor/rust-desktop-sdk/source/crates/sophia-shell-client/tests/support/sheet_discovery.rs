use super::{Peer, Profile, ShellConnection, UnixListener, WAIT, options, peer};
use peer::{CONTENT_GRANT_EPOCH, EPOCH, Object};
use sophia_shell_client::panel_sheet::Layout;
use sophia_shell_protocol::{shell_files::*, *};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const GRANT: ContentGrant = ContentGrant {
    connection_epoch: EPOCH,
    content_grant_epoch: CONTENT_GRANT_EPOCH,
};
const OUTPUT: ContentOutputId = ContentOutputId {
    id: 21,
    generation: 5,
};
const ALLOCATION: ContentAllocationId = ContentAllocationId {
    id: 11,
    generation: 1,
};

pub(super) fn connect(revision: u16, required: u64) -> (ShellConnection, Peer) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "sheet-discovery-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let listener = UnixListener::bind(&path).unwrap();
    let profile = Profile {
        role: "bar",
        revision,
        capabilities: required | 2,
        limits_published: true,
    };
    let thread = std::thread::spawn(move || Peer::handshake(listener, profile));
    let mut client = ShellConnection::connect_files(&path, options(revision, required)).unwrap();
    let peer = thread.join().unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(matches!(
        client.take_content().unwrap(),
        Some((_, ShellContentRecord::Limits(_)))
    ));
    (client, peer)
}

pub(super) fn bytes() -> Vec<u8> {
    let mut data = b"SS1D".to_vec();
    data.extend(128u32.to_le_bytes());
    for word in [
        EPOCH,
        CONTENT_GRANT_EPOCH,
        41,
        21,
        5,
        11,
        1,
        71,
        1920,
        24,
        226,
        128,
        7680,
        184320,
        0x34325258,
    ] {
        data.extend(word.to_le_bytes());
    }
    data
}

fn next(client: &mut ShellConnection, peer: &mut Peer) -> ShellContentRecord {
    let until = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < until);
        peer.pump();
        client.poll_io().unwrap();
        if let Some((_, record)) = client.take_content().unwrap() {
            return record;
        }
    }
}

pub(super) fn allocated() -> (ShellConnection, Peer) {
    let (mut client, mut peer) = connect(17, 0x0400_0781);
    let facts = ContentOutputFacts {
        grant: GRANT,
        facts_generation: 41,
        outputs: vec![ContentOutputFactsEntry {
            output: OUTPUT,
            local_width: 1920,
            local_height: 1080,
            scale_generation: 71,
            scale_numerator: 1,
            scale_denominator: 1,
        }],
    };
    let outputs = encode_shell_file_outputs(
        ShellFileHeader {
            kind: ShellFileKind::Outputs,
            connection_epoch: EPOCH,
            submission_id: 0,
            sequence: 0,
        },
        &ShellFileTransactionRecord {
            transaction: TransactionId::from_raw(80),
            record: ShellContentRecord::OutputFacts(facts),
        },
    )
    .unwrap();
    peer.objects.insert(
        "outputs".into(),
        Object {
            qid: 50,
            bytes: outputs,
            chunk: 64,
        },
    );
    let event = peer.published(ShellFileKind::Outputs, 41, 50);
    peer.push(event);
    assert!(matches!(
        next(&mut client, &mut peer),
        ShellContentRecord::OutputFacts(_)
    ));
    let placement = ContentAllocationResult {
        grant: GRANT,
        output: OUTPUT,
        allocation: ALLOCATION,
        allocation_request_id: 1,
        status: 1,
        reason: 0,
        parent: Default::default(),
        scale_generation: 71,
        scale_numerator: 1,
        scale_denominator: 1,
        logical: ContentLogicalRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 24,
        },
        pixel: ContentPixelRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 24,
        },
        allowed_reservation_extent: 24,
        margins: Default::default(),
        acknowledged_anchor: Default::default(),
    };
    let body = encode_shell_file_allocation_result_body(&ShellFileTransactionRecord {
        transaction: TransactionId::from_raw(11),
        record: ShellContentRecord::AllocationResult(placement),
    })
    .unwrap();
    let event = peer.event(ShellFileKind::AllocationResult, &body);
    peer.push(event);
    assert!(matches!(
        next(&mut client, &mut peer),
        ShellContentRecord::AllocationResult(_)
    ));
    (client, peer)
}

fn discover(data: Vec<u8>) -> Result<Layout, sophia_shell_client::ShellClientError> {
    let (mut client, mut peer) = allocated();
    peer.objects.insert(
        "sheet".into(),
        Object {
            qid: 51,
            bytes: data,
            chunk: 13,
        },
    );
    client.begin_panel_sheet().unwrap();
    assert!(client.begin_panel_sheet().is_err());
    assert_eq!(client.take_panel_sheet_layout().unwrap(), None);
    let until = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < until);
        peer.pump();
        if let Err(error) = client.poll_io() {
            assert!(client.take_panel_sheet_layout().is_err());
            assert!(client.begin_panel_sheet().is_err());
            return Err(error);
        }
        if let Some(layout) = client.take_panel_sheet_layout()? {
            assert_eq!(peer.walk_count("sheet"), 1);
            let last = peer.object_reads.last().unwrap();
            assert_eq!(
                (last.node.as_str(), last.offset, last.count, last.returned),
                ("sheet", 128, 1, 0)
            );
            assert!(client.take_panel_sheet_layout().is_err());
            assert!(client.begin_panel_sheet().is_err());
            return Ok(layout);
        }
    }
}

#[test]
fn only_allocated_sheet_can_walk() {
    for (revision, mask) in [
        (6, 0x81),
        (10, 0x8781),
        (16, 0x0200_0781),
        (17, 0x0400_0781),
    ] {
        let (mut client, mut peer) = connect(revision, mask);
        assert!(client.begin_panel_sheet().is_err());
        client.poll_io().unwrap();
        peer.pump();
        assert_eq!(peer.walk_count("sheet"), 0);
    }
}

#[test]
fn fragmented_sheet_requires_exact_eof_and_one_take() {
    assert_eq!(
        discover(bytes()).unwrap(),
        Layout {
            grant: GRANT,
            topology: 41,
            output: OUTPUT,
            allocation: ALLOCATION,
            scale_generation: 71,
            width: 1920,
            height: 24,
            render_major: 226,
            render_minor: 128,
            pitch: 7680,
            bytes: 184320,
            fourcc: 0x34325258
        }
    );
    let mut short = bytes();
    short.pop();
    assert!(discover(short).is_err());
    let mut long = bytes();
    long.push(0);
    assert!(discover(long).is_err());
}

#[test]
fn identity_and_raster_changes_are_terminal() {
    for offset in [0, 4, 8, 16, 24, 32, 40, 48, 56, 64, 72, 80, 120] {
        let mut data = bytes();
        data[offset] ^= 1;
        assert!(discover(data).is_err(), "offset {offset}");
    }
    for (offset, value) in [
        (88, 1u64 << 32),
        (96, 1 << 32),
        (104, 7676),
        (104, 7681),
        (104, 7684),
        (104, 1 << 32),
        (112, 184319),
        (112, 4194305),
        (120, 0x1_34325258),
    ] {
        let mut data = bytes();
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        assert!(discover(data).is_err(), "offset {offset} value {value}");
    }
}

#[test]
fn unread_sheet_wakes_and_a_new_topology_invalidates_it() {
    let (mut client, mut peer) = allocated();
    peer.objects.insert(
        "sheet".into(),
        Object {
            qid: 51,
            bytes: bytes(),
            chunk: 128,
        },
    );
    client.begin_panel_sheet().unwrap();
    let until = Instant::now() + WAIT;
    while !peer.opens.iter().any(|(name, _)| name == "sheet-offer") {
        assert!(Instant::now() < until);
        peer.pump();
        client.poll_io().unwrap();
    }
    assert!(
        client.io_interest().unwrap().immediate,
        "ready sheet lost its wake"
    );
    client.set_automatic_snapshot_fetch(false).unwrap();
    let event = peer.published(ShellFileKind::Outputs, 42, 52);
    peer.push(event);
    peer.pump();
    assert!(client.poll_io().is_err());
    assert!(client.take_panel_sheet_layout().is_err());
}

#[test]
fn clunk_must_complete_and_close_cannot_release_a_layout() {
    let (mut client, mut peer) = allocated();
    peer.objects.insert(
        "sheet".into(),
        Object {
            qid: 51,
            bytes: bytes(),
            chunk: 128,
        },
    );
    peer.hold_clunks = true;
    client.begin_panel_sheet().unwrap();
    let until = Instant::now() + WAIT;
    while peer.held_clunks == 0 {
        assert!(Instant::now() < until);
        peer.pump();
        client.dispatch(Instant::now(), 31).unwrap();
        assert_eq!(client.take_panel_sheet_layout().unwrap(), None);
    }
    assert_eq!(peer.object_reads.last().unwrap().offset, 128);
    peer.close();
    while client.poll_io().is_ok() && client.io_interest().is_ok() {
        assert!(Instant::now() < until);
    }
    assert!(client.take_panel_sheet_layout().is_err());
    assert!(client.begin_panel_sheet().is_err());
}

#[test]
fn padding_is_allowed_but_missing_discovery_is_terminal() {
    let mut padded = bytes();
    padded[104..112].copy_from_slice(&8192u64.to_le_bytes());
    padded[112..120].copy_from_slice(&196608u64.to_le_bytes());
    assert_eq!(discover(padded).unwrap().pitch, 8192);
    let (mut client, mut peer) = allocated();
    peer.error_nodes.insert("sheet".into(), 2);
    client.begin_panel_sheet().unwrap();
    let until = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < until);
        peer.pump();
        if client.poll_io().is_err() {
            break;
        }
    }
    assert!(client.take_panel_sheet_layout().is_err());
    assert!(client.begin_panel_sheet().is_err());
    assert_eq!(peer.walk_count("sheet"), 1);
}
