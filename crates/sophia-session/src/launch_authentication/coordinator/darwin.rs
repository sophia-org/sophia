use super::*;

impl LaunchCoordinator {
    /// Join the kernel pin from the exact spawn, before requesting activation.
    pub fn pin_diagnostic(
        &mut self,
        registration: Registration,
        supervisor: &mut ProcessSupervisor,
        now: Instant,
    ) -> Result<(), Error> {
        let book = self.book(registration)?;
        let record = book.record(registration.launch)?;
        if !matches!(record.phase, Phase::Spawning)
            || record.darwin_child.is_some()
            || now >= record.deadline
        {
            return Err(Error::Stale);
        }
        match supervisor.launch_custody(&record.reservation, record.role) {
            Ok(Some(custody)) => {
                record.darwin_child = Some(custody.task());
                Ok(())
            }
            result => {
                book.revoke(registration.launch, now)?;
                Err(result.err().map_or(Error::Stale, Error::Io))
            }
        }
    }
}
