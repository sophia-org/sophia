//! A transport for a known launch can only narrow existing authority.
//! No independent grants or wrapper-to-child delegation on Darwin.
use super::{Attempt, Authority, Errno, RoleAuthentication, Verdict};
use crate::launch_authentication::{LaunchBook, LaunchId, Phase};
use std::os::unix::net::UnixStream;

mod connector;
pub(super) use connector::Connector;

impl RoleAuthentication {
    pub(in crate::launch_authentication) fn with_darwin_worker(
        mut self,
        worker: &crate::launch_authentication::WorkerAuthority,
        wire: UnixStream,
    ) -> Result<Self, Errno> {
        if self.closed
            || self.darwin.is_some()
            || self.state.starts() != 0
            || self.scope.session != worker.session()
            || self.scope.audience != worker.audience()
            || !self.ingress.same_connection(&worker.ingress())
        {
            return Err(Errno::ESTALE);
        }
        self.darwin = Some(Connector::bind(
            &wire,
            Some(&worker.darwin_child),
            worker.darwin_registration(),
            worker.identity(),
            worker.session(),
            worker.audience(),
        )?);
        Ok(self)
    }

    /// The trusted owner supplies this transport's accepted socket before
    /// beginning any conversation. Keep the same endpoint across Tversion.
    pub fn bind_darwin_connector(
        &mut self,
        book: &LaunchBook,
        id: LaunchId,
        wire: &UnixStream,
    ) -> Result<(), Errno> {
        if self.closed
            || self.darwin.is_some()
            || self.state.starts() != 0
            || !book.ready()
            || self.scope.session != book.session
            || !self.ingress.same_connection(&book.ingress)
        {
            return Err(Errno::ESTALE);
        }
        let record = book
            .darwin_record(id.generation())
            .filter(|r| r.phase == Phase::Active && r.audiences.contains(self.scope.audience))
            .ok_or(Errno::EACCES)?;
        self.darwin = Some(Connector::bind(
            wire,
            record.darwin_child.as_ref(),
            &record.worker_active,
            record.delegation.identity,
            book.session,
            self.scope.audience,
        )?);
        Ok(())
    }
}

pub(super) fn qualify(
    connector: Option<&Connector>,
    authority: &Authority<'_>,
    attempt: Attempt,
    verdict: Option<Verdict>,
) -> Result<(), Errno> {
    let connector = connector.ok_or(Errno::EACCES)?;
    let registration = match authority {
        Authority::Owner { book, .. } => {
            let record = book
                .darwin_record(connector.launch())
                .ok_or(Errno::ESTALE)?;
            &record.worker_active
        }
        Authority::Worker(worker) => worker.darwin_registration(),
    };
    connector.check(
        registration,
        attempt,
        verdict.map(|v| (v.attempt, v.identity)),
    )
}
