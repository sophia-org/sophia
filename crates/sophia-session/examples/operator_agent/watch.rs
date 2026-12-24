//! One inspection attachment per grant. The caller and the focus witness
//! keep independent event handles so neither can advance the other's cursor.
use sophia_9p_client::client::{Client, ClientError, ClientLimits, File};
use sophia_9p_client::records::Errno;
use sophia_protocol::inspection::{
    INSPECTION_MAX_SNAPSHOT_BYTES, InspectionSnapshotRecord, InspectionState, TrialSnapshot,
    decode_inspection_snapshot,
};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub(super) struct View {
    client: Client,
    root: File,
    generation: u64,
}

pub(super) struct Watch {
    events: Option<File>,
    offset: u64,
    sequence: u64,
    loss: u64,
}

#[derive(serde::Serialize)]
#[serde(tag = "status", content = "snapshot", rename_all = "snake_case")]
pub(super) enum Update {
    Timeout,
    Changed(TrialSnapshot),
    Gap(TrialSnapshot),
}

impl View {
    pub(super) fn open(stream: UnixStream, generation: u64) -> Option<Self> {
        let mut client = Client::over(stream, ClientLimits::default()).ok()?;
        let root = client.attach(b"", b"").ok()?;
        Some(Self {
            client,
            root,
            generation,
        })
    }

    pub(super) fn snapshot(&mut self, end: Instant) -> Option<InspectionSnapshotRecord> {
        let record = decode_inspection_snapshot(&self.read_snapshot(b"snapshot", end)?).ok()?;
        self.ready(&record).then_some(record)
    }

    fn ready(&self, record: &InspectionSnapshotRecord) -> bool {
        record.generation == self.generation && record.snapshot.state == InspectionState::Ready
    }

    fn read_snapshot(&mut self, name: &[u8], end: Instant) -> Option<Vec<u8>> {
        loop {
            let mut file = match self.client.walk(&self.root, &[name]) {
                Ok(file) => file,
                Err(ClientError::Remote(Errno::ENOENT)) if name == b"trial-snapshot" => {
                    let left = end.checked_duration_since(Instant::now())?;
                    std::thread::sleep(left.min(Duration::from_millis(10)));
                    continue;
                }
                Err(_) => return None,
            };
            let result = self.client.open(&mut file, false).and_then(|()| {
                self.client
                    .read_to_end(&file, INSPECTION_MAX_SNAPSHOT_BYTES)
            });
            self.client.clunk(file).ok()?;
            match result {
                Ok(bytes) => return Some(bytes),
                // Loss invalidates the old record before its replacement exists.
                Err(ClientError::Remote(Errno::EAGAIN | Errno::ESTALE)) => {
                    let left = end.checked_duration_since(Instant::now())?;
                    std::thread::sleep(left.min(Duration::from_millis(10)));
                }
                Err(_) => return None,
            }
        }
    }

    pub(super) fn close(&mut self, watch: &mut Option<Watch>) -> Option<()> {
        if let Some(file) = watch.take().and_then(|w| w.events) {
            self.client.clunk(file).ok()?;
        }
        Some(())
    }

    pub(super) fn inspect(
        &mut self,
        watch: &mut Option<Watch>,
        end: Instant,
    ) -> Option<TrialSnapshot> {
        self.close(watch)?;
        let trial = TrialSnapshot::decode(&self.read_snapshot(b"trial-snapshot", end)?).ok()?;
        let record = &trial.record;
        self.ready(record).then_some(())?;
        let mut events = self.client.walk(&self.root, &[b"events"]).ok()?;
        let events = match self.client.open(&mut events, false) {
            Ok(()) => Some(events),
            // History can be lost between opening the snapshot and the watch.
            Err(ClientError::Remote(Errno::ESTALE)) => {
                self.client.clunk(events).ok()?;
                None
            }
            Err(_) => return None,
        };
        *watch = Some(Watch {
            events,
            offset: record.event_offset,
            sequence: record.sequence,
            loss: record.loss_generation,
        });
        Some(trial)
    }

    pub(super) fn wait(&mut self, watch: &mut Option<Watch>, end: Instant) -> Option<Update> {
        let old = watch.as_ref()?;
        let (sequence, offset, loss) = (old.sequence, old.offset, old.loss);
        // One byte is a wakeup. Only a newly validated, coherent snapshot
        // supplies state. A flushed read leaves the same cursor usable.
        let stale = match &old.events {
            Some(file) => match self.client.read_until(file, old.offset, 1, end) {
                Ok(None) => return Some(Update::Timeout),
                Ok(Some(bytes)) if bytes.len() == 1 => false,
                Err(ClientError::Remote(Errno::ESTALE)) => true,
                _ => return None,
            },
            None => true,
        };
        let trial = self.inspect(watch, end)?;
        let record = &trial.record;
        if record.sequence <= sequence
            || record.event_offset <= offset
            || record.loss_generation < loss
        {
            return None;
        }
        Some(if stale || record.loss_generation != loss {
            Update::Gap(trial)
        } else {
            Update::Changed(trial)
        })
    }
}

pub(super) fn deadline() -> Instant {
    Instant::now() + Duration::from_millis(500)
}
