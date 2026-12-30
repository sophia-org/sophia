//! Exactly one launch channel and at most one role-specific companion.
use super::*;

pub(super) fn command(
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    process: SupervisedProcessKind,
    channel: LaunchChannel,
) -> Result<Command, ProtectionDomainLaunchError> {
    use std::os::fd::AsRawFd as _;
    if launch
        .environment
        .iter()
        .any(|(key, _)| key == LAUNCH_AUTH_FD_ENV)
    {
        return Err(ProtectionDomainLaunchError::ReservedEnvironment);
    }
    let mut configured = launch
        .clone()
        .env(LAUNCH_AUTH_FD_ENV, channel.child.as_raw_fd().to_string());
    if let Some(issuer) = &channel.issuer {
        if process != SupervisedProcessKind::NamespaceClient {
            return Err(ProtectionDomainLaunchError::RoleMismatch {
                process,
                required: ProtectionDomainRole::NamespaceClient,
            });
        }
        configured = configured.env(GRANT_ISSUER_FD_ENV, issuer.as_raw_fd().to_string());
    }
    let companion = channel.issuer;
    // A source belongs solely to one protected shell. It never has
    // issuer authority or an issuer environment variable.
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        feature = "experimental-resident-transfer"
    ))]
    let companion = if let Some(source) = channel.panel_source {
        if process != SupervisedProcessKind::Shell || companion.is_some() {
            return Err(ProtectionDomainLaunchError::RoleMismatch {
                process,
                required: ProtectionDomainRole::MetadataShell,
            });
        }
        configured = configured.env("SOPHIA_PIXEL_SOURCE_FD", source.as_raw_fd().to_string());
        Some(source)
    } else {
        companion
    };
    let mut command = bubblewrap_command(&configured, domain, prepare_launch_host)?;
    sophia_linux_peer::inherit_launch_fds_on_exec(&mut command, channel.child.into(), companion)
        .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
    Ok(command)
}
