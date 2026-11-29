//! Diagnostic build only. Count message types across arbitrary stream splits.
//! No 9P contents, names or peer-supplied identifiers are logged.
#[derive(Default)]
pub(super) struct Frames {
    header: [u8; 5],
    have: usize,
    skip: usize,
    pub(super) bytes: u64,
    pub(super) total: u64,
    pub(super) reads: u64,
    pub(super) writes: u64,
}

impl Frames {
    pub(super) fn consume(&mut self, mut bytes: &[u8]) {
        self.bytes += bytes.len() as u64;
        while !bytes.is_empty() {
            if self.skip != 0 {
                let n = self.skip.min(bytes.len());
                self.skip -= n;
                bytes = &bytes[n..];
                continue;
            }
            let n = (5 - self.have).min(bytes.len());
            self.header[self.have..self.have + n].copy_from_slice(&bytes[..n]);
            self.have += n;
            bytes = &bytes[n..];
            if self.have == 5 {
                let len = u32::from_le_bytes(self.header[..4].try_into().unwrap()) as usize;
                // Diagnostics operate on the same private byte snapshot as the
                // decoder. An invalid frame stops the census for this direction.
                self.skip = if len < 7 { usize::MAX } else { len - 5 };
                self.have = 0;
                self.total += 1;
                match self.header[4] {
                    116 | 117 => self.reads += 1,
                    118 | 119 => self.writes += 1,
                    _ => (),
                }
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Census {
    pub(super) send: Frames,
    pub(super) recv: Frames,
    pub(super) batches: u64,
    pub(super) bells: u64,
    pub(super) hints: std::cell::Cell<u64>,
    pub(super) full: u64,
    pub(super) peak: usize,
}
impl Drop for Census {
    fn drop(&mut self) {
        eprintln!(
            "ring_census pid={} tx={} rx={} tx_bytes={} rx_bytes={} tx_read={} rx_read={} tx_write={} rx_write={} batches={} bells={} hint_reads={} full={} peak_slots={}",
            std::process::id(),
            self.send.total,
            self.recv.total,
            self.send.bytes,
            self.recv.bytes,
            self.send.reads,
            self.recv.reads,
            self.send.writes,
            self.recv.writes,
            self.batches,
            self.bells,
            self.hints.get(),
            self.full,
            self.peak
        );
    }
}
