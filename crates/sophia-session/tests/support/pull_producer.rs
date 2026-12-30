//! A protected fixture client using the shared file on its own window.
//! Build offers independently from the server codec and verify each reply.
use super::*;
use crate::namespace_launch::dispatch::transfer::picture;
use sophia_protocol::{
    ContentReason, ShellContentRecord, shell_files::decode_shell_file_resource_status,
};

const SIZE: (u32, u32) = (1920, 512);
const BYTES: u64 = 1920 * 512 * 4;

fn word(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

struct Source {
    fid: Fid,
    file: std::fs::File,
    discovery: Vec<u8>,
    sequence: u64,
}

impl Source {
    fn open(app: &mut Application) -> Self {
        let (file, discovery) = app.pull_source();
        let name = app.window;
        let fid = app.open(&[b"windows", name.as_bytes(), b"pixel-pull-v1"], 2);
        assert_eq!(app.read(fid, 88), discovery);
        Self {
            fid,
            file,
            discovery,
            sequence: 0,
        }
    }

    fn draw(&mut self, app: &mut Application, frame: u64) {
        let (serial, size) = app.configured;
        assert_eq!(size, SIZE);
        self.file.write_all_at(&picture(frame), 0).unwrap();
        let mut offer = b"SP1O".to_vec();
        offer.extend_from_slice(&128_u32.to_le_bytes());
        offer.extend_from_slice(&self.discovery[8..32]);
        for v in [frame, 1, frame] {
            offer.extend_from_slice(&v.to_le_bytes());
        }
        offer.extend_from_slice(&self.discovery[40..72]);
        offer.extend_from_slice(&serial.to_le_bytes());
        for v in [1920_i32, 512, 7680, 1, 0, 0, 1920, 512] {
            offer.extend_from_slice(&v.to_le_bytes());
        }
        app.write(self.fid, &offer);
        let q = self.event(app, b"SP1Q", frame);
        assert_eq!(&q[64..80], &offer[112..128]);
        assert_eq!((word(&q, 80), word(&q, 88)), (BYTES, 0));
    }

    fn event(&mut self, app: &mut Application, magic: &[u8; 4], frame: u64) -> Vec<u8> {
        let b = app.read(self.fid, 96);
        self.sequence += 1;
        assert_eq!(b.len(), 96);
        assert_eq!(&b[..4], magic);
        assert_eq!(&b[4..8], &96u32.to_le_bytes());
        assert_eq!(&b[8..32], &self.discovery[8..32]);
        assert_eq!(
            [word(&b, 32), word(&b, 40), word(&b, 48), word(&b, 56)],
            [self.sequence, frame, 1, frame]
        );
        b
    }

    fn settled(&mut self, app: &mut Application, frame: u64, reason: ContentReason) {
        let b = app.read(self.fid, 88);
        self.sequence += 1;
        assert_eq!(
            (word(&b, 8), word(&b, 24)),
            (app.epochs.connection_epoch, self.sequence)
        );
        let record = decode_shell_file_resource_status(&b).unwrap();
        assert_eq!(record.transaction.raw(), frame);
        let ShellContentRecord::ResourceStatus(s) = record.record else {
            unreachable!()
        };
        assert_eq!(s.grant.connection_epoch, app.epochs.connection_epoch);
        assert_eq!(s.grant.content_grant_epoch, app.epochs.content_grant_epoch);
        assert_eq!((s.resource.id, s.resource.generation), (1, frame));
        assert_eq!((s.reason, s.next_ordinal), (reason as u16, 0));
        assert_eq!(
            (s.status, s.admitted_bytes),
            if reason == ContentReason::None {
                (2, BYTES)
            } else {
                (4, 0)
            }
        );
        let r = self.event(app, b"SP1R", frame);
        assert_eq!(&r[64..88], &[0; 24]);
        assert_eq!(word(&r, 88), reason as u64);
    }
}

pub(in crate::namespace_launch) fn transfer_client(pipe: Pipeline, root: Fid) {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let limit = Some(1024 * 1024);
    setrlimit(
        Resource::Memlock,
        Rlimit {
            current: limit,
            maximum: limit,
        },
    )
    .unwrap();
    assert_eq!(getrlimit(Resource::Memlock).maximum, limit);
    assert_eq!(getrlimit(Resource::Nofile).maximum, Some(256));
    let case = std::env::var("SOPHIA_TEST_LOCK_REPORT").unwrap();
    let mut app = Application::attached(pipe, root);
    app.join_named_channel(Path::new("."), b"pixel-channel-pull-v1", 19);
    app.create(1);
    let mut source = Source::open(&mut app);
    source.draw(&mut app, 1);
    source.settled(&mut app, 1, ContentReason::None);
    for serial in 2..=4 {
        app.configure();
        assert_eq!(app.configured.0, serial);
        if serial == 3 && case == "superseded" {
            source.draw(&mut app, 2);
        }
    }
    app.write(
        app.requests,
        &AppRequest::Create {
            request: 2,
            width: 0,
            height: 0,
        }
        .encode()
        .unwrap(),
    );
    // Keep the connection and source alive across the authorization check.
    let pending = app.pipe.read(app.events, 0, 48).unwrap();
    if case != "superseded" {
        source.draw(&mut app, 2);
    }
    match case.as_str() {
        "current" | "neighbour" => source.settled(&mut app, 2, ContentReason::None),
        "superseded" => source.settled(&mut app, 2, ContentReason::Cancelled),
        "interrupted" | "silent" | "revoked" => {} // Quarantine, no reusable credit.
        _ => panic!("unrecognized trial"),
    }
    match app.pipe.wait(pending, Instant::now() + LIMIT) {
        Ok(Reply::Error(errno)) => assert_eq!(errno.0, 116),
        Err(sophia_9p_client::pipeline::PipelineError::Io(
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::BrokenPipe,
        )) => {}
        other => panic!("revoked application read: {other:?}"),
    }
    drop(source);
}
