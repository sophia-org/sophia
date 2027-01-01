//! Shared protected launch construction for legacy and independent components.
pub use super::gpu::ShellGpuLaunchEvidence as ComponentGpuLaunchEvidence;
use super::gpu::ShellGpuLaunchPolicy;
use crate::shell_component_connections::ComponentConnectionKey;
use sophia_backend_live::LiveRenderDeviceIdentitySnapshot;
use sophia_config::{ShellComponentConfig, ShellComponentRole};
use sophia_runtime::{
    ProcessLaunchSpec, ProtectionDomainRole, ProtectionDomainSpec, ProtectionPath,
};
use std::path::{Path, PathBuf};

type LaunchResult<T> = Result<T, Box<dyn std::error::Error>>;

const WORK_STATS_ENV: &str = "SOPHIA_SHELL_WORK_STATS";

// Pins apply only to the direct pull producer and its request comparisons.
#[cfg(all(
    any(test, feature = "experimental-linux-shell"),
    feature = "native-pixel-pull",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub(crate) mod linux;

mod outputs;
mod tests;
pub(crate) use outputs::{validate_output_profile, validate_output_reload};

/// Operator-selected launch policy, never negotiated from a client request.
/// Preparation opens no device or display. Per-attempt GPU preparation still
/// performs the existing exact identity revalidation before process launch.
pub struct ShellComponentLaunch {
    selection: ShellComponentConfig,
    panel_thickness: Option<u16>,
    pub(super) gpu: ShellGpuLaunchPolicy,
}

pub(super) enum ComponentProgram<'a> {
    Serve(&'a Path),
    #[cfg(all(
        feature = "experimental-panel-loan",
        target_os = "linux",
        target_pointer_width = "64",
        target_has_atomic = "64"
    ))]
    Sheet(&'a Path),
}

impl<'a> From<&'a Path> for ComponentProgram<'a> {
    fn from(path: &'a Path) -> Self {
        Self::Serve(path)
    }
}

impl ShellComponentLaunch {
    /// A standalone launch has no owner for a second source or its helper.
    pub fn new(
        selection: ShellComponentConfig,
        panel_thickness: Option<u16>,
        device: Option<LiveRenderDeviceIdentitySnapshot>,
    ) -> LaunchResult<Self> {
        if selection.each_output {
            return Err(r#"bar outputs "each" requires the protected Session owner"#.into());
        }
        Self::for_session(selection, panel_thickness, device)
    }

    pub(super) fn for_session(
        mut selection: ShellComponentConfig,
        panel_thickness: Option<u16>,
        device: Option<LiveRenderDeviceIdentitySnapshot>,
    ) -> LaunchResult<Self> {
        outputs::validate_selection(std::slice::from_ref(&selection))?;
        if !selection.executable.is_absolute() {
            return Err("component executable must be absolute".into());
        }
        if selection.role == ShellComponentRole::Bar && panel_thickness.is_none_or(|v| v == 0) {
            return Err("bar component requires a positive panel allowance".into());
        }
        if selection.role == ShellComponentRole::Edge
            && selection.gpu != sophia_config::ShellGpuMode::Denied
        {
            return Err("edge providers require CPU images".into());
        }
        if let Some(config) = selection.config.as_mut() {
            let resolved = sophia_config::resolve_component_config(config)?;
            // A user may add or remove their own file before a later attempt,
            // so each one looks again.
            if let Some(path) = resolved.filter(|_| !sophia_config::is_home_relative(config)) {
                *config = path;
            }
        }
        let gpu = ShellGpuLaunchPolicy::new(selection.gpu, device)?;
        let panel_thickness = match selection.role {
            ShellComponentRole::Descriptor => {
                return Err("descriptor components use the descriptor presentation owner".into());
            }
            ShellComponentRole::Bar => Some(selection.reservation.map_or(
                panel_thickness.ok_or("bar allowance absent")?,
                |reservation| reservation.max_thickness,
            )),
            ShellComponentRole::Dock | ShellComponentRole::Edge => Some(
                selection
                    .reservation
                    .filter(|r| r.max_thickness > 0)
                    .ok_or("persistent component requires an explicit positive reservation")?
                    .max_thickness,
            ),
            ShellComponentRole::ApplicationLauncher => None,
        };
        Ok(Self {
            panel_thickness,
            selection,
            gpu,
        })
    }

    pub fn selection(&self) -> &ShellComponentConfig {
        &self.selection
    }

    /// Intended for ShellComponentProcesses::start, after that owner reserves
    /// the exact attempt. Returned errors are handled by its retained supervisor.
    pub fn prepare(
        &self,
        key: ComponentConnectionKey,
        socket: &Path,
    ) -> LaunchResult<(ProcessLaunchSpec, Option<ComponentGpuLaunchEvidence>)> {
        self.prepare_program(
            key,
            socket,
            ComponentProgram::Serve(&self.selection.executable),
        )
    }

    pub(super) fn prepare_program(
        &self,
        key: ComponentConnectionKey,
        socket: &Path,
        program: ComponentProgram<'_>,
    ) -> LaunchResult<(ProcessLaunchSpec, Option<ComponentGpuLaunchEvidence>)> {
        if key.grant.connection_epoch == 0 || key.grant.content_grant_epoch == 0 {
            return Err("component launch requires a reserved nonzero grant".into());
        }
        let base = base_launch_spec(
            program,
            socket,
            self.selection.transport,
            self.panel_thickness,
            self.selection.config.as_deref(),
        )?;
        #[cfg(target_os = "linux")]
        let base = if self.selection.role == ShellComponentRole::Bar
            && let Ok(path) = std::fs::canonicalize("/etc/localtime")
            && let Some(zone) = zoneinfo_name(&path)
        {
            // The bar has its own zone data. Do not grant access to the host file.
            base.env("SOPHIA_SHELL_TIME_ZONE", zone)
        } else {
            base
        };
        self.gpu.prepare_observed(&base, key.grant.connection_epoch)
    }
}

#[cfg(any(test, target_os = "linux"))]
fn zoneinfo_name(resolved: &Path) -> Option<&str> {
    let name = resolved
        .strip_prefix("/usr/share/zoneinfo")
        .ok()?
        .to_str()?;
    (name.as_bytes().first()?.is_ascii_alphabetic()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+-/".contains(&b)))
    .then_some(name)
}

pub(super) fn base_launch_spec<'a>(
    program: impl Into<ComponentProgram<'a>>,
    socket: &Path,
    wire: sophia_config::ShellTransportSelection,
    panel_thickness: Option<u16>,
    selected_config: Option<&Path>,
) -> LaunchResult<ProcessLaunchSpec> {
    let parent = socket
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or("metadata shell socket requires an absolute parent")?;
    let mut domain = ProtectionDomainSpec::linux_namespace([ProtectionDomainRole::MetadataShell])?
        .path(ProtectionPath::read_only(parent))?;
    let private_config: Option<PathBuf> = selected_config
        .map(sophia_config::resolve_component_config)
        .transpose()?
        .flatten();
    if let Some(path) = private_config.as_ref() {
        domain = domain.path(ProtectionPath::read_only(path))?;
    }
    let mut spec = match program.into() {
        ComponentProgram::Serve(path) => ProcessLaunchSpec::new(path).arg("--serve"),
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        ComponentProgram::Sheet(path) => {
            domain = domain.path(ProtectionPath::read_only("/run/sophia-panel"))?;
            ProcessLaunchSpec::new(path)
        }
    }
    .env(wire.socket_env(), socket)
    .process_group()
    .protection_domain(domain);
    if let Some(thickness) = panel_thickness {
        spec = spec.env("SOPHIA_SHELL_BAR_THICKNESS", thickness.to_string());
    }
    if let Some(path) = private_config {
        spec = spec.env("SOPHIA_SHELL_CONFIG", path);
    }
    Ok(with_work_statistics(
        spec,
        std::env::var_os(WORK_STATS_ENV).as_deref(),
    ))
}

fn with_work_statistics(
    spec: ProcessLaunchSpec,
    selected: Option<&std::ffi::OsStr>,
) -> ProcessLaunchSpec {
    // Protected launches clear the environment; forward only this exact opt-in.
    if selected == Some(std::ffi::OsStr::new("1")) {
        spec.env(WORK_STATS_ENV, "1")
    } else {
        spec
    }
}
