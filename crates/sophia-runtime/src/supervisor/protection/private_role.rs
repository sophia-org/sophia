//! The private WM and its Linux namespace monitor control must request the same resources.
use super::*;

pub(super) fn validate_private_wm(
    process: SupervisedProcessKind,
    launch: &ProcessLaunchSpec,
    domain: &ProtectionDomainSpec,
    extra: bool,
) -> Result<(), ProtectionDomainLaunchError> {
    let mut expected = ProtectionDomainSpec::new(
        domain.backend,
        BTreeSet::from([ProtectionDomainRole::SpatialPolicy]),
    )
    .path(ProtectionPath::read_only(&launch.program))
    .map_err(|_| ProtectionDomainLaunchError::InvalidBinding(launch.program.clone().into()))?;
    // Only Session's Linux namespace monitor control may select a wrapper.
    if domain.backend == ProtectionBackendKind::LinuxNamespace {
        expected.bubblewrap = domain.bubblewrap.clone();
    }
    if process != SupervisedProcessKind::WindowManager
        || domain != &expected
        || extra
        || !launch.args.is_empty()
        || !launch.environment.is_empty()
        || !launch.removed_environment.is_empty()
        || launch.working_directory.is_some()
        || !launch.process_group
    {
        return Err(ProtectionDomainLaunchError::Spawn(
            "expected only the private WM executable and streams".into(),
        ));
    }
    Ok(())
}
