//! A raw 9P2000.L peer for `sophia_shell_fs_v1` tests: exactly the bytes a
//! client writes, with no Sophia transport code. Shared by runtime and Session.
#![allow(dead_code)]
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use sophia_protocol::shell_files::*;

/// A raw 9P2000.L peer: exactly the bytes a client writes, no Sophia codec
/// for the transport itself.
pub struct Peer {
    stream: UnixStream,
    tag: u16,
    offset: u64,
    queued: VecDeque<Vec<u8>>,
    revision: u16,
}

impl Peer {
    pub fn connect(path: &std::path::Path) -> Self {
        let stream = UnixStream::connect(path).unwrap();
        Self::from_stream(stream)
    }

    pub fn from_stream(stream: UnixStream) -> Self {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        Self {
            stream,
            tag: 0,
            offset: 0,
            queued: VecDeque::new(),
            revision: 8,
        }
    }

    /// Attach on the supplied authentication fid and open the journal files.
    pub fn authenticate(&mut self) {
        let version = [
            65_536u32.to_le_bytes().as_slice(),
            &8u16.to_le_bytes(),
            b"9P2000.L",
        ]
        .concat();
        assert_eq!(self.rpc(100, &version).unwrap().0, 101);
        let auth = [
            10u32.to_le_bytes().as_slice(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(self.rpc(102, &auth).unwrap().0, 103);
        let attach = [
            1u32.to_le_bytes().as_slice(),
            &10u32.to_le_bytes(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(self.rpc(104, &attach).unwrap().0, 105);
        self.open(2, b"events", 0);
        self.open(3, b"submit", 1);
        self.open(4, b"ack", 1);
    }

    pub fn into_stream(self) -> UnixStream {
        self.stream
    }

    pub fn set_revision(&mut self, revision: u16) {
        self.revision = revision;
    }

    pub fn rpc(&mut self, kind: u8, body: &[u8]) -> io::Result<(u8, Vec<u8>)> {
        self.rpc_with_prefix(kind, body, 7 + body.len(), || {})
    }

    /// An empty event read must remain pending across a following request.
    /// Rgetattr fences the Tread without adding an owner command; Tflush then
    /// cancels the pending read. An unexpected Rread fails the tag assertion.
    pub fn no_event(&mut self) {
        assert!(self.queued.is_empty(), "unexpected buffered event");
        self.tag += 1;
        let read_tag = self.tag;
        let mut request = 23u32.to_le_bytes().to_vec();
        request.push(116);
        request.extend(read_tag.to_le_bytes());
        request.extend(2u32.to_le_bytes());
        request.extend(self.offset.to_le_bytes());
        request.extend(65500u32.to_le_bytes());
        self.stream.write_all(&request).unwrap();
        assert_eq!(
            self.rpc(
                24,
                &[1u32.to_le_bytes().as_slice(), &0x7ffu64.to_le_bytes()].concat()
            )
            .unwrap()
            .0,
            25
        );
        assert_eq!(self.rpc(108, &read_tag.to_le_bytes()).unwrap().0, 109);
    }

    pub fn shutdown(&mut self) {
        self.stream.shutdown(std::net::Shutdown::Both).unwrap();
    }

    /// Exposes a sent prefix to a test barrier before writing the rest. This
    /// lets an owner test control fragmentation without scheduling sleeps.
    pub fn rpc_with_prefix(
        &mut self,
        kind: u8,
        body: &[u8],
        prefix: usize,
        sent: impl FnOnce(),
    ) -> io::Result<(u8, Vec<u8>)> {
        let tag = if kind == 100 {
            u16::MAX
        } else {
            self.tag += 1;
            self.tag
        };
        let mut bytes = ((7 + body.len()) as u32).to_le_bytes().to_vec();
        bytes.push(kind);
        bytes.extend(tag.to_le_bytes());
        bytes.extend(body);
        assert!(prefix <= bytes.len());
        self.stream.write_all(&bytes[..prefix])?;
        sent();
        self.stream.write_all(&bytes[prefix..])?;
        let mut header = [0; 7];
        self.stream.read_exact(&mut header)?;
        assert_eq!(u16::from_le_bytes(header[5..].try_into().unwrap()), tag);
        let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((7..=65536).contains(&size));
        let mut body = vec![0; size - 7];
        self.stream.read_exact(&mut body)?;
        Ok((header[4], body))
    }

    pub fn setup(&mut self) {
        let version = [
            65536u32.to_le_bytes().as_slice(),
            &8u16.to_le_bytes(),
            b"9P2000.L",
        ]
        .concat();
        assert_eq!(self.rpc(100, &version).unwrap().0, 101);
        let attach = [
            1u32.to_le_bytes().as_slice(),
            &u32::MAX.to_le_bytes(),
            &[0; 4],
            &u32::MAX.to_le_bytes(),
        ]
        .concat();
        assert_eq!(self.rpc(104, &attach).unwrap().0, 105);
        self.open(2, b"events", 0);
        self.open(3, b"submit", 1);
        self.open(4, b"ack", 1);
    }

    pub fn walk(&mut self, fid: u32, name: &[u8]) {
        assert_eq!(self.walk_reply(fid, name).0, 111);
    }

    pub fn walk_reply(&mut self, fid: u32, name: &[u8]) -> (u8, Vec<u8>) {
        let walk = [
            1u32.to_le_bytes().as_slice(),
            &fid.to_le_bytes(),
            &1u16.to_le_bytes(),
            &(name.len() as u16).to_le_bytes(),
            name,
        ]
        .concat();
        self.rpc(110, &walk).unwrap()
    }

    pub fn open(&mut self, fid: u32, name: &[u8], mode: u32) {
        self.walk(fid, name);
        let reply = self.rpc(12, &[fid.to_le_bytes(), mode.to_le_bytes()].concat());
        let (kind, body) = reply.unwrap();
        let name = String::from_utf8_lossy(name);
        assert_eq!(kind, 13, "opening {name}: {body:?}");
    }

    pub fn write(&mut self, fid: u32, bytes: &[u8]) -> (u8, Vec<u8>) {
        self.rpc(
            118,
            &[
                fid.to_le_bytes().as_slice(),
                &0u64.to_le_bytes(),
                &(bytes.len() as u32).to_le_bytes(),
                bytes,
            ]
            .concat(),
        )
        .unwrap()
    }

    /// Walks from the root through every name, then opens with `mode`.
    pub fn open_path(&mut self, fid: u32, names: &[&[u8]], mode: u32) -> (u8, Vec<u8>) {
        let mut walk = [
            1u32.to_le_bytes().as_slice(),
            &fid.to_le_bytes(),
            &(names.len() as u16).to_le_bytes(),
        ]
        .concat();
        for name in names {
            walk.extend((name.len() as u16).to_le_bytes());
            walk.extend(*name);
        }
        assert_eq!(self.rpc(110, &walk).unwrap().0, 111);
        self.rpc(12, &[fid.to_le_bytes(), mode.to_le_bytes()].concat())
            .unwrap()
    }

    /// One Twrite at `offset`; the reply is returned unchecked.
    pub fn write_at(&mut self, fid: u32, offset: u64, bytes: &[u8]) -> (u8, Vec<u8>) {
        self.rpc(
            118,
            &[
                fid.to_le_bytes().as_slice(),
                &offset.to_le_bytes(),
                &(bytes.len() as u32).to_le_bytes(),
                bytes,
            ]
            .concat(),
        )
        .unwrap()
    }

    pub fn clunk(&mut self, fid: u32) {
        assert_eq!(self.rpc(120, &fid.to_le_bytes()).unwrap().0, 121);
    }

    /// Send every write before reading any reply. This tests the shell
    /// export's wire-order guarantee, independently of either SDK's driver.
    pub fn write_burst(&mut self, fid: u32, writes: &[(u64, &[u8])]) -> Vec<(u8, Vec<u8>)> {
        let mut requests = Vec::new();
        let first = self.tag + 1;
        for (offset, bytes) in writes {
            self.tag += 1;
            requests.extend(((23 + bytes.len()) as u32).to_le_bytes());
            requests.push(118);
            requests.extend(self.tag.to_le_bytes());
            requests.extend(fid.to_le_bytes());
            requests.extend(offset.to_le_bytes());
            requests.extend((bytes.len() as u32).to_le_bytes());
            requests.extend_from_slice(bytes);
        }
        self.stream.write_all(&requests).unwrap();
        (first..=self.tag)
            .map(|tag| {
                let mut header = [0; 7];
                self.stream.read_exact(&mut header).unwrap();
                assert_eq!(u16::from_le_bytes(header[5..].try_into().unwrap()), tag);
                let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
                assert!((7..=65536).contains(&size));
                let mut body = vec![0; size - 7];
                self.stream.read_exact(&mut body).unwrap();
                (header[4], body)
            })
            .collect()
    }

    /// One Twrite whose reply is deliberately left unread, for tests
    /// that must stage request bytes in the socket while the owner
    /// holds its turns. The tag sequence advances exactly as for an
    /// answered write; the caller must consume the reply with
    /// [`Self::read_reply`] before any other request is answered, so
    /// a write reply is never mistaken for an event.
    pub fn write_unanswered(&mut self, fid: u32, bytes: &[u8]) -> u16 {
        self.tag += 1;
        let mut request = ((23 + bytes.len()) as u32).to_le_bytes().to_vec();
        request.push(118);
        request.extend(self.tag.to_le_bytes());
        request.extend(fid.to_le_bytes());
        request.extend(0u64.to_le_bytes());
        request.extend((bytes.len() as u32).to_le_bytes());
        request.extend_from_slice(bytes);
        self.stream.write_all(&request).unwrap();
        self.tag
    }

    /// Consumes one outstanding reply, asserting it answers
    /// `expected_tag`. Replies arrive in request order.
    pub fn read_reply(&mut self, expected_tag: u16) -> (u8, Vec<u8>) {
        let mut header = [0; 7];
        self.stream.read_exact(&mut header).unwrap();
        assert_eq!(
            u16::from_le_bytes(header[5..].try_into().unwrap()),
            expected_tag,
            "reply answers an unexpected tag"
        );
        let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        assert!((7..=65536).contains(&size));
        let mut body = vec![0; size - 7];
        self.stream.read_exact(&mut body).unwrap();
        (header[4], body)
    }

    pub fn read(&mut self, fid: u32, offset: u64) -> Vec<u8> {
        self.try_read(fid, offset).unwrap()
    }

    pub fn try_read(&mut self, fid: u32, offset: u64) -> io::Result<Vec<u8>> {
        let (kind, body) = self.rpc(
            116,
            &[
                fid.to_le_bytes().as_slice(),
                &offset.to_le_bytes(),
                &65500u32.to_le_bytes(),
            ]
            .concat(),
        )?;
        assert_eq!(kind, 117);
        Ok(body[4..].to_vec())
    }

    /// Epoch, submission and sequence. Revision 20 has records that the older
    /// decoder does not know.
    fn identity(&self, bytes: &[u8], class: ShellFileClass) -> (u64, u64, u64) {
        if self.revision == 20 {
            let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
            return (word(8), word(16), word(24));
        }
        let header = decode_shell_file_record_at_revision(bytes, class, self.revision)
            .unwrap()
            .header;
        (
            header.connection_epoch,
            header.submission_id,
            header.sequence,
        )
    }

    /// Stages `bytes` in a fresh transaction fid and submits them. Returns
    /// the submit reply; the transaction stays open until `clear`.
    pub fn submit(&mut self, bytes: &[u8]) -> (u8, Vec<u8>) {
        let (connection_epoch, submission_id, _) = self.identity(bytes, ShellFileClass::Candidate);
        self.open(5, b"transaction", 2);
        assert_eq!(self.write(5, bytes).0, 119);
        let submit = encode_shell_file_submit(ShellFileSubmit {
            connection_epoch,
            submission_id,
            candidate_bytes: bytes.len() as u32,
        })
        .unwrap();
        self.write(3, &submit)
    }

    pub fn clear(&mut self) {
        assert_eq!(self.rpc(120, &5u32.to_le_bytes()).unwrap().0, 121);
    }

    pub fn next_event(&mut self) -> Vec<u8> {
        self.try_next_event().unwrap()
    }

    /// Refusal tests may observe export teardown before its final read reply.
    /// Return I/O errors so the caller can check them against the owner's result.
    pub fn try_next_event(&mut self) -> io::Result<Vec<u8>> {
        self.try_event_with(|rest| u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize)
    }

    pub fn try_event_with(&mut self, size_of: impl Fn(&[u8]) -> usize) -> io::Result<Vec<u8>> {
        if let Some(bytes) = self.queued.pop_front() {
            return Ok(bytes);
        }
        let bytes = self.try_read(2, self.offset)?;
        self.offset += bytes.len() as u64;
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            let size = size_of(rest);
            assert!((4..=rest.len()).contains(&size));
            self.queued.push_back(rest[..size].to_vec());
            rest = &rest[size..];
        }
        Ok(self.queued.pop_front().expect("nonempty read"))
    }

    pub fn ack(&mut self, bytes: &[u8]) {
        self.try_ack(bytes).unwrap();
    }

    /// The next journal byte after all events already fetched by this peer.
    pub fn event_offset(&self) -> u64 {
        assert!(self.queued.is_empty());
        self.offset
    }

    pub fn try_ack(&mut self, bytes: &[u8]) -> io::Result<()> {
        let (connection_epoch, _, sequence) = self.identity(bytes, ShellFileClass::Event);
        let ack = encode_shell_file_ack(ShellFileAck {
            connection_epoch,
            sequence,
        })
        .unwrap();
        let reply = self.rpc(
            118,
            &[
                4u32.to_le_bytes().as_slice(),
                &0u64.to_le_bytes(),
                &(ack.len() as u32).to_le_bytes(),
                &ack,
            ]
            .concat(),
        )?;
        assert_eq!(reply.0, 119);
        Ok(())
    }

    /// Submits, reads and acknowledges the custody record, clears the fid.
    pub fn submit_acknowledged(&mut self, bytes: &[u8], id: u64) {
        assert_eq!(self.submit(bytes).0, 119);
        let submitted = self.next_event();
        assert_eq!(
            decode_shell_file_submitted_at_revision(&submitted, self.revision)
                .unwrap()
                .submission_id,
            id
        );
        self.ack(&submitted);
        self.clear();
    }
}
