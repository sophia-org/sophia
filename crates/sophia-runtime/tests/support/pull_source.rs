//! In-process producer for the isolated mixed settlement workload.
use super::*;

impl PullPanel {
    pub(crate) fn local_producer(&mut self) -> (std::fs::File, Writer) {
        (
            self.source.take().unwrap(),
            self.receiver.before_writer_handoff(1).unwrap(),
        )
    }
}
