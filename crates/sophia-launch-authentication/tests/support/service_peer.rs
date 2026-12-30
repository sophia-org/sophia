//! A small client of the service files, shared by the tests that launch one.
#![allow(dead_code)]
use sophia_9p_client::pipeline::{Pipeline, Reply};
use sophia_9p_client::records::Fid;
use sophia_protocol::service_files::*;
#[cfg(target_os = "linux")]
use sophia_runtime::SOPHIA_SERVICE_9P_SOCKET_ENV;
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// The files of one signed-in connection, from inside a sandbox.
pub struct Peer {
    pub pipe: Pipeline,
    pub root: Fid,
    events: Fid,
    pub epoch: u64,
    offset: u64,
    submission: u64,
}

pub fn answer(pipe: &mut Pipeline, tag: sophia_9p_client::records::Tag) -> Reply {
    pipe.wait(tag, Instant::now() + Duration::from_secs(5))
        .unwrap()
}

pub fn open(pipe: &mut Pipeline, root: Fid, name: &[u8], mode: u32) -> Fid {
    let (tag, fid) = pipe.walk(root, &[name]).unwrap();
    assert!(matches!(answer(pipe, tag), Reply::Walk(_)));
    let tag = pipe.lopen(fid, mode).unwrap();
    assert!(matches!(answer(pipe, tag), Reply::Lopen { .. }));
    fid
}

fn write(pipe: &mut Pipeline, fid: Fid, bytes: &[u8]) {
    let tag = pipe.write(fid, 0, bytes).unwrap();
    assert_eq!(answer(pipe, tag), Reply::Write(bytes.len() as u32));
}

pub fn read(pipe: &mut Pipeline, fid: Fid, offset: u64) -> Vec<u8> {
    let tag = pipe.read(fid, offset, 4096).unwrap();
    match answer(pipe, tag) {
        Reply::Read(bytes) => bytes,
        other => panic!("{other:?}"),
    }
}

impl Peer {
    #[cfg(target_os = "linux")]
    pub fn sign_in(profile: &[u8]) -> Self {
        let socket = std::env::var_os(SOPHIA_SERVICE_9P_SOCKET_ENV).unwrap();
        let role = UnixStream::connect(socket).unwrap();
        let relay = sophia_runtime::inherited_launch_channel().unwrap();
        let mut login =
            sophia_launch_client::Client::over(role, relay, b"service", profile).unwrap();
        while !login.ready() {
            login.poll().unwrap();
            login.wait_for_io(Duration::from_millis(10)).unwrap();
        }
        let signed_in = login.into_authenticated().unwrap();
        Self::negotiate(signed_in.role, signed_in.root)
    }

    pub fn negotiate(mut pipe: Pipeline, root: Fid) -> Self {
        let api = open(&mut pipe, root, b"api", 0);
        let api = String::from_utf8(read(&mut pipe, api, 0)).unwrap();
        let epoch = api
            .split_whitespace()
            .find_map(|word| word.strip_prefix("epoch="))
            .unwrap()
            .parse()
            .unwrap();
        let events = open(&mut pipe, root, b"events", 0);
        let mut peer = Self {
            pipe,
            root,
            events,
            epoch,
            offset: 0,
            submission: 0,
        };
        peer.submit(ServiceFileCandidate::Negotiate {
            minimum_revision: 1,
            maximum_revision: 1,
        });
        peer
    }

    pub fn submit(&mut self, value: ServiceFileCandidate) {
        self.try_submit(value).unwrap();
    }

    pub fn try_submit(&mut self, value: ServiceFileCandidate) -> Result<(), sophia_9p::Errno> {
        self.submission += 1;
        let bytes = encode_service_file_candidate(self.epoch, self.submission, value).unwrap();
        let control = ServiceFileSubmit {
            connection_epoch: self.epoch,
            submission_id: self.submission,
            candidate_bytes: bytes.len() as u32,
        };
        let transaction = open(&mut self.pipe, self.root, b"transaction", 2);
        write(&mut self.pipe, transaction, &bytes);
        let submit = open(&mut self.pipe, self.root, b"submit", 1);
        let bytes = control.encode().unwrap();
        let tag = self.pipe.write(submit, 0, &bytes).unwrap();
        let result = match answer(&mut self.pipe, tag) {
            Reply::Write(n) if n as usize == bytes.len() => Ok(()),
            Reply::Error(error) => Err(error),
            other => panic!("{other:?}"),
        };
        for fid in [transaction, submit] {
            let tag = self.pipe.clunk(fid).unwrap();
            answer(&mut self.pipe, tag);
        }
        result
    }

    /// Wait for the next events, acknowledge them and return them.
    pub fn events(&mut self) -> Vec<ServiceFileEvent> {
        let bytes = read(&mut self.pipe, self.events, self.offset);
        self.offset += bytes.len() as u64;
        let (mut rest, mut events, mut sequence) = (&bytes[..], Vec::new(), 0);
        while !rest.is_empty() {
            let size = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
            let (header, event) = decode_service_file_event(&rest[..size]).unwrap();
            sequence = header.sequence;
            events.push(event);
            rest = &rest[size..];
        }
        let ack = open(&mut self.pipe, self.root, b"ack", 1);
        let record = ServiceFileAck {
            connection_epoch: self.epoch,
            sequence,
        };
        write(&mut self.pipe, ack, &record.encode().unwrap());
        let tag = self.pipe.clunk(ack).unwrap();
        answer(&mut self.pipe, tag);
        events
    }

    pub fn demand(&mut self, wanted: bool) -> u64 {
        loop {
            for event in self.events() {
                if let ServiceFileEvent::Demand { generation, active } = event
                    && active == wanted
                {
                    return generation;
                }
            }
        }
    }
}
