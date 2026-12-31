//! Choose once per Session. The named control remains the default. A private
//! provider never binds a socket path or falls back to a different launcher.
use super::*;
use crate::launch_authentication::startup::Started;
use rustix::event::PollFd;
use std::{io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::live_session) enum Launcher {
    Bubblewrap(PathBuf),
    #[cfg(feature = "experimental-linux-services")]
    Native,
}

impl Launcher {
    pub(in crate::live_session) fn parse(
        args: &[String],
        bubblewrap: &Path,
    ) -> Result<Self, String> {
        let mut requested = args
            .iter()
            .filter(|s| *s == "--service-launch" || s.starts_with("--service-launch="));
        let choice = requested.next().map(String::as_str);
        if requested.next().is_some() {
            return Err("select --service-launch only once".into());
        }
        match choice {
            None | Some("--service-launch=bubblewrap") => Ok(Self::Bubblewrap(bubblewrap.into())),
            #[cfg(feature = "experimental-linux-services")]
            Some("--service-launch=native") => Ok(Self::Native),
            Some(other) => Err(format!("unsupported service launcher {other:?}")),
        }
    }

    pub(super) fn prepare(
        &self,
        selection: &sophia_config::ServiceProviderConfig,
        host: &HostServices,
        directory: &Path,
    ) -> Result<(Transport, ProcessLaunchSpec), Box<dyn std::error::Error>> {
        let id = service_id(selection.service);
        let spec = ProcessLaunchSpec::new(&selection.executable).process_group();
        match self {
            Self::Bubblewrap(path) => {
                let transport = ServiceFileTransport::bind(
                    directory,
                    rustix::process::geteuid().as_raw(),
                    ServiceAccess::Provider(id),
                    ServiceFileLimits::default(),
                    host.clone(),
                )?;
                let domain =
                    ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::ServiceProvider])?
                        .bubblewrap_path(path)
                        .path(ProtectionPath::read_only(directory))?;
                let spec = spec
                    .env(SOPHIA_SERVICE_9P_SOCKET_ENV, transport.socket_path())
                    .protection_domain(domain);
                Ok((Transport::Named(Box::new(transport)), spec))
            }
            #[cfg(feature = "experimental-linux-services")]
            Self::Native => {
                let domain = ProtectionDomainSpec::linux_provider(id)?;
                Ok((Transport::Private(None), spec.protection_domain(domain)))
            }
        }
    }
}

pub(super) enum Transport {
    Named(Box<ServiceFileTransport>),
    #[cfg(feature = "experimental-linux-services")]
    Private(Option<Box<sophia_runtime::service_files::InheritedProvider>>),
}

impl ServiceProvider {
    pub(super) fn authorize(
        &mut self,
        mut started: Started,
        now: Instant,
    ) -> (Child, io::Result<()>) {
        let supervisor = &mut started.supervisor;
        let result = match &mut self.transport {
            Transport::Named(transport) => transport
                .authorize(supervisor, started.factory, now)
                .map_err(io::Error::other),
            #[cfg(feature = "experimental-linux-services")]
            Transport::Private(slot) => started
                .provider_stream
                .take()
                .filter(|_| slot.is_none())
                .ok_or_else(|| io::Error::other("missing or repeated private provider stream"))
                .and_then(|stream| {
                    sophia_runtime::service_files::InheritedProvider::authorize(
                        stream,
                        service_id(self.name),
                        self.service.clone(),
                        supervisor,
                        started.factory,
                        now,
                    )
                })
                .map(|connection| *slot = Some(Box::new(connection))),
        };
        (
            Child {
                supervisor: started.supervisor,
                _lease: started.lease,
            },
            result,
        )
    }
}

impl Transport {
    pub(super) fn named(&self) -> bool {
        matches!(self, Self::Named(_))
    }

    pub(super) fn visit_poll_fds<'a>(&'a self, visit: impl FnMut(PollFd<'a>)) {
        match self {
            Self::Named(t) => t.visit_poll_fds(visit),
            #[cfg(feature = "experimental-linux-services")]
            Self::Private(t) => {
                if let Some(t) = t {
                    t.visit_poll_fds(visit)
                }
            }
        }
    }

    pub(super) fn withdraw_for_shutdown(&mut self, now: Instant) {
        match self {
            Self::Named(t) => t.withdraw_for_shutdown(now),
            #[cfg(feature = "experimental-linux-services")]
            Self::Private(t) => {
                if let Some(t) = t {
                    t.withdraw_for_shutdown(now)
                }
            }
        }
    }

    pub(super) fn revoke(&mut self, now: Instant) {
        match self {
            Self::Named(t) => t.revoke(now),
            #[cfg(feature = "experimental-linux-services")]
            Self::Private(t) => {
                if let Some(mut t) = t.take() {
                    t.revoke(now)
                }
            }
        }
    }

    pub(super) fn poll(&mut self, now: Instant) -> io::Result<ServiceTurn> {
        match self {
            Self::Named(t) => t.poll(now),
            #[cfg(feature = "experimental-linux-services")]
            Self::Private(Some(t)) => t.poll(now),
            #[cfg(feature = "experimental-linux-services")]
            Self::Private(None) => Ok(ServiceTurn::Ended),
        }
    }
}
