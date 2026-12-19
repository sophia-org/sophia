//! Bounded blocking requester for a supplied portal connection. Run this only
//! on a clipboard worker, never on the Session input/render owner. Transport
//! possession is not admission: the server must register its end separately.

use sophia_9p_client::pipeline::{Pipeline, PipelineError, PipelineLimits, Reply};
use sophia_9p_client::records::{Errno, Fid, Tag};
use sophia_protocol::portal_files::*;
use sophia_protocol::{PortalBrokerResponseDecision, PortalGrant, PortalGrantState, PortalRequest};
use std::collections::VecDeque;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[cfg(all(
    test,
    feature = "portal-transport",
    target_os = "linux",
    target_pointer_width = "64",
    target_has_atomic = "64"
))]
#[path = "../tests/support/portal_journal.rs"]
mod journal_tests;

#[derive(Debug)]
pub enum PortalFileClientError {
    Transport(PipelineError),
    Remote(Errno),
    Protocol(&'static str),
}
impl std::fmt::Display for PortalFileClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "portal requester: {self:?}")
    }
}
impl std::error::Error for PortalFileClientError {}
impl From<PipelineError> for PortalFileClientError {
    fn from(error: PipelineError) -> Self {
        Self::Transport(error)
    }
}
type Result<T> = std::result::Result<T, PortalFileClientError>;
use PortalFileClientError::Protocol;

fn upload_chunk_bytes(msize: u32, iounit: u32) -> usize {
    // The pipeline has validated msize. Twrite spends 23 bytes on framing.
    let capacity = (msize - 23).min(16 * 1024);
    capacity.min(if iounit == 0 { u32::MAX } else { iounit }) as usize
}

/// One transfer per admitted connection. The overall deadline includes version,
/// negotiation, source collection by the caller, upload and terminal settlement.
pub struct PortalFileClient {
    pipeline: Pipeline,
    root: Fid,
    journal: Fid,
    epoch: u64,
    deadline: Instant,
    offset: u64,
    sequence: u64,
    submission: u64,
    pending: VecDeque<PortalFileEvent>,
    grant: Option<PortalGrant>,
    requested: bool,
    revision: PortalFileRevision,
    max_payload: u64,
    broker_generation: u64,
}

impl PortalFileClient {
    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub fn uses_local_ring(&self) -> bool {
        self.pipeline.uses_control_ring()
    }

    #[cfg(all(
        feature = "portal-transport",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    pub(crate) fn upgrade(mut self, side: std::os::fd::OwnedFd) -> Result<Self> {
        use rustix::event::{PollFd, PollFlags, poll};
        let p = &mut self.pipeline;
        p.discover_local_transport(self.root, side, Instant::now())?;
        while let Some(end) = p.control_deadline() {
            let left = self
                .deadline
                .min(end)
                .checked_duration_since(Instant::now())
                .ok_or(PipelineError::Timeout)?;
            let interest = p.io_interest()?;
            if !interest.immediate {
                let mut flags = PollFlags::IN;
                if interest.writable {
                    flags |= PollFlags::OUT;
                }
                let mut fds = [
                    PollFd::new(&*p, flags),
                    PollFd::from_borrowed_fd(
                        p.local_transport_source()
                            .ok_or(Protocol("missing transport channel"))?,
                        p.control_interest(),
                    ),
                ];
                let timeout = left.try_into().map_err(|_| PipelineError::Timeout)?;
                match poll(&mut fds, Some(&timeout)) {
                    Ok(_) => {}
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(e) => return Err(PipelineError::Io(std::io::Error::from(e).kind()).into()),
                }
            }
            p.poll()?;
        }
        Ok(self)
    }
    pub fn over(stream: UnixStream, epoch: u64, budget: Duration) -> Result<Self> {
        Self::over_revision(stream, epoch, budget, PortalFileRevision::V1)
    }

    pub(crate) fn over_revision(
        stream: UnixStream,
        epoch: u64,
        budget: Duration,
        revision: PortalFileRevision,
    ) -> Result<Self> {
        let mut client = Self::attach(stream, epoch, budget)?;
        client.revision = revision;
        client.submit(PortalFileCandidate::Negotiate(PortalNegotiate {
            minimum_revision: revision as u16,
            maximum_revision: revision as u16,
        }))?;
        if !matches!(client.event()?, PortalFileEvent::Negotiated) {
            return Err(Protocol("negotiation refused"));
        }
        if revision == PortalFileRevision::ClipboardV2 {
            client.max_payload = revision.payload_limit();
        }
        Ok(client)
    }

    fn attach(stream: UnixStream, epoch: u64, budget: Duration) -> Result<Self> {
        let deadline = Instant::now()
            .checked_add(budget)
            .ok_or(Protocol("deadline overflow"))?;
        if epoch == 0 {
            return Err(Protocol("zero connection epoch"));
        }
        let mut pipeline = Pipeline::over(stream, PipelineLimits::default(), budget)?;
        let (tag, root) = pipeline.attach(b"", b"")?;
        match pipeline.wait(tag, deadline)? {
            Reply::Attach(_) => {}
            Reply::Error(e) => return Err(PortalFileClientError::Remote(e)),
            _ => return Err(Protocol("attach reply")),
        }
        let mut client = Self {
            pipeline,
            root,
            journal: root,
            epoch,
            deadline,
            offset: 0,
            sequence: 0,
            submission: 0,
            pending: VecDeque::new(),
            grant: None,
            requested: false,
            revision: PortalFileRevision::V1,
            max_payload: 0,
            broker_generation: 0,
        };
        let limits = client.open(&[b"limits"], 0)?;
        let tag = client
            .pipeline
            .read(limits, 0, PORTAL_FILE_MAX_OBJECT_BYTES as u32)?;
        let Reply::Read(bytes) = client.reply(tag)? else {
            return Err(Protocol("limits reply"));
        };
        let limits_record =
            decode_portal_file_limits(&bytes, epoch).map_err(|_| Protocol("limits record"))?;
        client.max_payload = limits_record.max_payload_bytes.into();
        client.broker_generation = limits_record.broker_generation;
        client.close(limits)?;
        client.journal = client.open(&[b"events"], 0)?;
        Ok(client)
    }

    pub fn request(&mut self, request: PortalRequest) -> Result<PortalBrokerResponseDecision> {
        if self.requested {
            return Err(Protocol("one transfer per connection"));
        }
        self.requested = true;
        let transfer = request.transfer.transfer;
        let expected = PortalGrant {
            transfer,
            source_namespace: request.transfer.source_namespace,
            target_namespace: request.transfer.target_namespace,
            kind: request.transfer.kind,
            source_generation: request.transfer.generation,
            broker_generation: self.broker_generation,
            deadline_msec: request.deadline_msec,
            state: PortalGrantState::Active,
        };
        self.submit(PortalFileCandidate::TransferRequest(request))?;
        let PortalFileEvent::Decision(packet) = self.event()? else {
            return Err(Protocol("decision expected"));
        };
        if packet.transfer != transfer {
            return Err(Protocol("decision transfer mismatch"));
        }
        if let PortalBrokerResponseDecision::Allowed(grant) = &packet.decision {
            if *grant != expected {
                return Err(Protocol(
                    "grant does not match request and owner generation",
                ));
            }
            self.grant = Some(grant.clone());
        }
        Ok(packet.decision)
    }

    /// Returns the recipient's terminal result, not the successful write or
    /// Submitted receipt. A failure drops further client authority to upload.
    pub fn upload(&mut self, payload: &[u8]) -> Result<PortalGrantState> {
        let grant = self.grant.take().ok_or(Protocol("no unused grant"))?;
        if payload.len() as u64 > self.max_payload {
            return Err(Protocol("payload bound"));
        }
        let total_bytes = payload.len() as u64;
        self.submit(PortalFileCandidate::PayloadBegin(PortalPayloadBegin {
            transfer: grant.transfer,
            total_bytes,
        }))?;
        let (writer, iounit) = self.open_with_iounit(&[b"upload", b"0"], 1)?;
        let chunk_bytes = upload_chunk_bytes(self.pipeline.msize(), iounit);
        // One credit. Only a full Rwrite lets the next range leave the requester.
        for (index, chunk) in payload.chunks(chunk_bytes).enumerate() {
            self.write(writer, (index * chunk_bytes) as u64, chunk)?;
        }
        // Keep the writer alive through End: an earlier clunk revokes custody.
        self.submit(PortalFileCandidate::PayloadEnd(PortalPayloadEnd {
            transfer: grant.transfer,
            total_bytes,
        }))?;
        self.close(writer)?;
        let PortalFileEvent::TransferOutcome(outcome) = self.event()? else {
            return Err(Protocol("terminal outcome expected"));
        };
        if outcome.transfer != grant.transfer {
            return Err(Protocol("outcome transfer mismatch"));
        }
        Ok(outcome.state)
    }

    fn reply(&mut self, tag: Tag) -> Result<Reply> {
        match self.pipeline.wait(tag, self.deadline)? {
            Reply::Error(error) => Err(PortalFileClientError::Remote(error)),
            reply => Ok(reply),
        }
    }
    fn open(&mut self, names: &[&[u8]], flags: u32) -> Result<Fid> {
        self.open_with_iounit(names, flags).map(|(fid, _)| fid)
    }
    fn open_with_iounit(&mut self, names: &[&[u8]], flags: u32) -> Result<(Fid, u32)> {
        let (tag, fid) = self.pipeline.walk(self.root, names)?;
        if !matches!(self.reply(tag)?, Reply::Walk(qids) if qids.len() == names.len()) {
            return Err(Protocol("incomplete walk"));
        }
        let tag = self.pipeline.lopen(fid, flags)?;
        let Reply::Lopen { iounit, .. } = self.reply(tag)? else {
            return Err(Protocol("open reply"));
        };
        Ok((fid, iounit))
    }
    fn close(&mut self, fid: Fid) -> Result<()> {
        let tag = self.pipeline.clunk(fid)?;
        if !matches!(self.reply(tag)?, Reply::Clunk) {
            return Err(Protocol("clunk reply"));
        }
        Ok(())
    }
    fn write(&mut self, fid: Fid, offset: u64, bytes: &[u8]) -> Result<()> {
        let tag = self.pipeline.write(fid, offset, bytes)?;
        if !matches!(self.reply(tag)?, Reply::Write(n) if n as usize == bytes.len()) {
            return Err(Protocol("short control or payload write"));
        }
        Ok(())
    }
    fn submit(&mut self, candidate: PortalFileCandidate) -> Result<()> {
        self.submission = self
            .submission
            .checked_add(1)
            .ok_or(Protocol("submission overflow"))?;
        let bytes = encode_portal_file_candidate_for(
            self.revision,
            self.epoch,
            self.submission,
            &candidate,
        )
        .map_err(|_| Protocol("candidate encoding"))?;
        let tx = self.open(&[b"transaction"], 2)?;
        self.write(tx, 0, &bytes)?;
        let control = encode_portal_file_submit(PortalFileSubmit {
            connection_epoch: self.epoch,
            submission_id: self.submission,
            candidate_bytes: bytes.len() as u32,
        })
        .map_err(|_| Protocol("submit encoding"))?;
        let submit = self.open(&[b"submit"], 1)?;
        self.write(submit, 0, &control)?;
        self.close(submit)?;
        self.close(tx)?;
        match self.event()? {
            PortalFileEvent::Submitted(receipt)
                if receipt.submission_id == self.submission
                    && receipt.candidate_kind == candidate.kind() =>
            {
                Ok(())
            }
            _ => Err(Protocol("uncorrelated submission receipt")),
        }
    }
    fn event(&mut self) -> Result<PortalFileEvent> {
        if let Some(event) = self.pending.pop_front() {
            return Ok(event);
        }
        let tag = self.pipeline.read(self.journal, self.offset, 512)?;
        let Reply::Read(bytes) = self.reply(tag)? else {
            return Err(Protocol("events reply"));
        };
        if bytes.is_empty() {
            return Err(Protocol("empty journal reply"));
        }
        self.offset = self
            .offset
            .checked_add(bytes.len() as u64)
            .ok_or(Protocol("journal offset overflow"))?;
        let mut remaining = bytes.as_slice();
        while !remaining.is_empty() {
            let size = remaining.get(..4).ok_or(Protocol("truncated event"))?;
            let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
            let record = remaining.get(..size).ok_or(Protocol("event length"))?;
            let (header, event) = decode_portal_file_event_for(self.revision, record, self.epoch)
                .map_err(|_| Protocol("event encoding"))?;
            if self.sequence.checked_add(1) != Some(header.sequence) {
                return Err(Protocol("journal sequence"));
            }
            self.sequence = header.sequence;
            self.pending.push_back(event);
            remaining = &remaining[size..];
        }
        let ack = self.open(&[b"ack"], 1)?;
        let bytes = encode_portal_file_ack(PortalFileAck {
            connection_epoch: self.epoch,
            sequence: self.sequence,
        })
        .map_err(|_| Protocol("ack encoding"))?;
        self.write(ack, 0, &bytes)?;
        // The final refusal ACK retires the connection, including the ack fid.
        if !matches!(self.pending.back(), Some(PortalFileEvent::Refused)) {
            self.close(ack)?;
        }
        self.pending.pop_front().ok_or(Protocol("missing event"))
    }
}
