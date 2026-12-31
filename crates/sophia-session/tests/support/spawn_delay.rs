//! Pause delivery of a real protected launch without changing the launcher.
#![cfg(test)]
use super::*;

impl ProtectedSpawn {
    pub(crate) fn delay_completion(&mut self) -> impl FnOnce() + use<> {
        let (sender, result) = mpsc::sync_channel(1);
        let worker = std::mem::replace(&mut self.result, result);
        move || {
            let completed = worker
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            assert!(sender.send(completed).is_ok());
        }
    }
}
