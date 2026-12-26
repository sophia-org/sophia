//! The real role export on the in-memory 9P connection. The caller supplies
//! an admitted connection, its negotiation and a topology change. No image
//! socket, timing, authentication exchange or SDK is needed for these reads.
#[path = "../../../sophia-9p/tests/support/mod.rs"]
mod wire;
use sophia_9p::{Connection, ConnectionId, Export, Limits};
use wire::{Frame, tattach, tclunk, tflush, tlopen, tread, tversion, twalk};

const FILES: [(u32, &[u8]); 3] = [
    (1, b"image-channel"),
    (2, b"image-limits"),
    (3, b"image-formats"),
];

struct Peer<E: Export> {
    connection: Connection<E>,
    export: E,
}

impl<E: Export> Peer<E> {
    fn one(&mut self, request: &[u8]) -> Frame {
        let connection = &mut self.connection;
        assert_eq!(
            connection.receive(&mut self.export, request).unwrap(),
            request.len()
        );
        let reply = connection
            .write_output(&mut self.export, wire::frames)
            .unwrap();
        assert_eq!(
            reply.len(),
            1,
            "expected one immediate reply to {request:?}"
        );
        connection.sent(connection.output().len());
        assert_eq!(&reply[0].tag.to_le_bytes(), &request[5..7]);
        reply.into_iter().next().unwrap()
    }

    fn open(&mut self, fid: u32, name: &[u8]) {
        assert_eq!(self.one(&twalk(1, 0, fid, &[name])).walk().len(), 1);
        self.one(&tlopen(1, fid, 0)).lopen();
    }

    fn read_set(&mut self) -> [Vec<u8>; 3] {
        FILES.map(|(fid, _)| {
            let mut bytes = Vec::new();
            // Reach EOF by offset, including a short last read.
            for _ in 0..256 {
                let reply = self.one(&tread(1, fid, bytes.len() as u64, 37));
                let part = reply.data();
                if part.is_empty() {
                    assert!(!bytes.is_empty(), "empty snapshot on fid {fid}");
                    return bytes;
                }
                assert!(part.len() <= 37);
                bytes.extend(part);
            }
            panic!("no EOF on fixture fid {fid}")
        })
    }
}

pub(super) fn check<E: Export>(
    export: E,
    negotiate: impl FnOnce(&mut E) -> u64,
    replace: impl FnOnce(&mut E),
    single_pin: bool,
) {
    let mut peer = Peer {
        connection: Connection::new(
            ConnectionId(1),
            None,
            Limits::new(8192, 4096, 1, 16, 16384, 1).unwrap(),
        ),
        export,
    };
    peer.one(&tversion(wire::NOTAG, 8192, b"9P2000.L"))
        .version();
    peer.one(&tattach(1, 0, wire::NOFID, b"", b"")).attach();
    for (fid, name) in FILES {
        assert_eq!(
            peer.one(&twalk(1, 0, fid, &[name])).errno(),
            Some(wire::ENOENT)
        );
    }
    let tail = negotiate(&mut peer.export);
    for (fid, name) in FILES {
        peer.open(fid, name);
    }
    let first = peer.read_set();
    if single_pin {
        // Only the shell's two object feeds have one pin per attach.
        for (fid, name) in FILES.into_iter().skip(1) {
            let second = fid + 10;
            assert_eq!(peer.one(&twalk(1, 0, second, &[name])).walk().len(), 1);
            assert_eq!(peer.one(&tlopen(1, second, 0)).errno(), Some(16));
            assert_eq!(peer.one(&tclunk(1, second)).kind, 121);
        }
    }

    // Fill the sole waiting slot. A second event read must actually hit
    // the limit. Ready snapshot reads still have to finish immediately.
    peer.open(4, b"events");
    let pending = tread(2, 4, tail, 4096);
    assert_eq!(
        peer.connection.receive(&mut peer.export, &pending).unwrap(),
        pending.len()
    );
    assert!(peer.connection.output().is_empty());
    assert_eq!(peer.connection.waiting_count(), 1);
    assert_eq!(
        peer.one(&tread(3, 4, tail, 4096)).errno(),
        Some(wire::EAGAIN)
    );
    assert_eq!(peer.read_set(), first);
    replace(&mut peer.export);
    assert_eq!(peer.read_set(), first);
    for (fid, name) in FILES {
        assert_eq!(peer.one(&tclunk(1, fid)).kind, 121);
        peer.open(fid, name);
    }
    let next = peer.read_set();
    assert_ne!(first[0], next[0], "discovery follows formats");
    assert_eq!(first[1], next[1], "limits are fixed");
    assert_ne!(first[2], next[2], "formats must change");
    assert_eq!(peer.connection.waiting_count(), 1);
    assert_eq!(peer.one(&tflush(1, 2)).kind, 109);
    assert_eq!(peer.connection.waiting_count(), 0);
    peer.connection.close(&mut peer.export);
}
