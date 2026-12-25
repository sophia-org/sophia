//! Additional custody evidence from the direct spawn owner. A successful
//! capture cannot activate a record or replace the supervisor's checks.
use super::{Error, LaunchBook, LaunchId, LaunchReservation, Phase, Record};
use sophia_linux_peer::DarwinChild;
use std::{process::Child, sync::Arc, time::Instant};

impl LaunchBook {
    pub(super) fn darwin_record(&self, generation: u64) -> Option<&Record> {
        self.records
            .iter()
            .find(|r| r.delegation.identity.launch == generation)
    }

    /// Call once with the exact reservation taken into this protected spawn.
    /// Do not use a wrapper, a client-supplied PID, or a looked-up descendant.
    /// A failed spawn or capture still requires normal supervisor retirement.
    pub fn pin_darwin_child(
        &mut self,
        id: LaunchId,
        reservation: &LaunchReservation,
        child: &mut Child,
        now: Instant,
    ) -> Result<(), Error> {
        if !self.ready() {
            return Err(Error::Closed);
        }
        let record = self.record(id)?;
        if record.phase != Phase::Spawning
            || now >= record.deadline
            || &record.reservation != reservation
            || record.darwin_child.is_some()
        {
            return Err(Error::Stale);
        }
        match DarwinChild::pin(child) {
            Ok(pin) => record.darwin_child = Some(Arc::new(pin)),
            Err(error) => {
                self.revoke(id, now)?;
                return Err(error.into());
            }
        }
        Ok(())
    }
}
