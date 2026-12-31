//! In-process producer for the isolated mixed settlement workload.
use super::*;

impl PullPanel {
    /// This process stands in for the supervised producer.
    #[cfg(feature = "native-pixel-pull")]
    pub(crate) fn local_peer(&mut self) {
        let custody = crate::LaunchCustody::of_this_process();
        self.peer = Some((std::process::id(), custody));
    }

    pub(crate) fn local_producer(&mut self) -> (std::fs::File, Writer) {
        (
            self.source.take().unwrap(),
            self.receiver.before_writer_handoff(1).unwrap(),
        )
    }
}
