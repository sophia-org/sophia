//! Private entry points for tests with a supplied seat and installation.
#![cfg(test)]
use super::*;

impl AssistantLogin {
    pub(crate) fn with_test_seat(manager: OwnedFd, seat: Command) -> io::Result<()> {
        launch(manager, |_| Ok(seat))
    }
}

impl AssistantSupervisor {
    pub(crate) fn test_login(
        signer: &Path,
        command: Command,
        keyboard: File,
        manager_return: Option<OwnedFd>,
        mode: &str,
    ) -> io::Result<()> {
        let files = Installation::open(mode)?;
        let mut supervisor = Self::spawn(signer, files.store)?;
        supervisor.manager_return = manager_return;
        supervisor.run_prepared(
            command,
            files.profile,
            files.policies,
            files.receipts,
            keyboard,
            files.startup,
        )
    }
}
