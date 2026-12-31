//! Private Linux request comparison. This is a projection of a reserved
//! Session attempt. It cannot launch a process or take a channel.
use super::super::component_session::component_launch_identity;
use super::{ComponentConnectionKey, LaunchResult, Path, ShellComponentLaunch, ShellComponentRole};
use crate::shell_component_processes::ShellComponentProcesses;
use sophia_config::{ShellComponentEdge, ShellGpuMode};
use sophia_runtime::ShellContentAdmissionPolicy;
use std::num::NonZeroU16;
use std::os::unix::fs::{FileTypeExt, MetadataExt};

#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ShellRequest<'a> {
    pub key: ComponentConnectionKey,
    pub executable: &'a Path,
    pub shell: &'a Path,
    pub component: Component<'a>,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Component<'a> {
    Panel {
        config: &'a Path,
        thickness: NonZeroU16,
        reader: Option<&'a Path>,
    },
    Launcher,
}

// Check the kind and mode at preparation. The host launcher must still
// pin and verify the files at use, as for the broker.
fn endpoint(path: &Path) -> LaunchResult<(u64, u64)> {
    let metadata = path.symlink_metadata()?;
    if !path.is_absolute()
        || !metadata.file_type().is_socket()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o777 != 0o600
    {
        return Err("expected a private shell component socket".into());
    }
    Ok((metadata.dev(), metadata.ino()))
}

impl ShellComponentLaunch {
    pub(crate) fn linux_request<'a>(
        &'a self,
        owner: &'a ShellComponentProcesses,
        key: ComponentConnectionKey,
        policy: ShellContentAdmissionPolicy,
    ) -> LaunchResult<ShellRequest<'a>> {
        let selected = self.selection();
        if selected.gpu != ShellGpuMode::Denied
            || !matches!(
                policy,
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true
                }
            )
        {
            return Err("the Linux pull profile requires CPU content and discrete input".into());
        }
        let shell = owner.connections().reserved_shell_socket(key, selected)?;
        let (principal, role) = component_launch_identity(selected.role)
            .ok_or("component has no shell launch identity")?;
        let reader = owner.reserved_shell_reader(key, principal, role)?;
        let wants_reader = !selected.services.is_empty();
        if reader.is_some() != wants_reader
            || selected
                .service_actions
                .iter()
                .any(|name| !selected.services.contains(name))
        {
            return Err("shell service selection and reader disagree".into());
        }
        let shell_identity = endpoint(shell)?;
        let component = match selected.role {
            ShellComponentRole::Bar => {
                if selected
                    .reservation
                    .is_some_and(|r| r.edge != ShellComponentEdge::Top)
                {
                    return Err("the pull panel requires the top edge".into());
                }
                let config = selected
                    .config
                    .as_deref()
                    .ok_or("missing panel configuration")?;
                if !config.symlink_metadata()?.is_file() {
                    return Err("panel configuration must be a regular file".into());
                }
                if let Some(reader) = reader
                    && endpoint(reader)? == shell_identity
                {
                    return Err("shell and reader must have separate endpoints".into());
                }
                Component::Panel {
                    config,
                    thickness: self
                        .panel_thickness
                        .and_then(NonZeroU16::new)
                        .ok_or("missing positive panel thickness")?,
                    reader,
                }
            }
            ShellComponentRole::ApplicationLauncher
                if selected.reservation.is_none()
                    && selected.config.is_none()
                    && reader.is_none() =>
            {
                Component::Launcher
            }
            _ => return Err("unsupported Linux pull component grants".into()),
        };
        Ok(ShellRequest {
            key,
            executable: &selected.executable,
            shell,
            component,
        })
    }
}
