//! Operator selections, not peer identities or effective capability grants.
use std::path::PathBuf;

use kdl::KdlNode;

use crate::{DesktopProfileError, ShellGpuMode};

/// Maximum independently selected component owners in one Session.
pub const MAX_SHELL_COMPONENTS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellComponentRole {
    /// Engine-rendered descriptors, tabs, shortcuts and launcher candidates.
    Descriptor,
    Bar,
    ApplicationLauncher,
    Dock,
    /// One persistent CPU provider with discrete input on a reserved edge.
    Edge,
}

impl ShellComponentRole {
    pub const fn record_name(self) -> &'static str {
        match self {
            Self::Descriptor => "descriptor",
            Self::Bar => "bar",
            Self::ApplicationLauncher => "application_launcher",
            Self::Dock => "dock",
            Self::Edge => "edge",
        }
    }
}

/// Logical output edge reserved by an operator-selected persistent component.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShellComponentEdge {
    Top,
    Bottom,
    Left,
    Right,
}
impl ShellComponentEdge {
    pub const fn wire(self) -> u16 {
        match self {
            Self::Top => 1,
            Self::Bottom => 3,
            Self::Left => 4,
            Self::Right => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShellComponentReservation {
    pub edge: ShellComponentEdge,
    pub max_thickness: u16,
}

/// The wire one component's connection uses, fixed at startup. The retired
/// IPC selector is refused; transport never changes the role's grants.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ShellTransportSelection {
    /// `sophia_shell_fs_v1` over 9P2000.L.
    #[default]
    NineP2000L,
}

impl ShellTransportSelection {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "9p2000.L" => Ok(Self::NineP2000L),
            _ => Err("shell transport must be 9p2000.L"),
        }
    }

    /// The KDL value, matching the WM's `--wm-transport` names.
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::NineP2000L => "9p2000.L",
        }
    }

    /// The environment variable that names the component's 9P endpoint.
    pub const fn socket_env(self) -> &'static str {
        match self {
            Self::NineP2000L => "SOPHIA_SHELL_9P_SOCKET",
        }
    }
}

/// Which pointer events beyond a click a bar may receive. None implies another.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShellPointerPermissions {
    pub hover: bool,
    pub press: bool,
    pub drag: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShellComponentConfig {
    pub id: String,
    pub role: ShellComponentRole,
    pub executable: PathBuf,
    pub config: Option<PathBuf>,
    pub gpu: ShellGpuMode,
    pub reservation: Option<ShellComponentReservation>,
    pub transport: ShellTransportSelection,
    /// The services this component may read. It learns of no other.
    pub services: Vec<crate::ServiceName>,
    /// Those of them that it may also change.
    pub service_actions: Vec<crate::ServiceName>,
    pub pointer: ShellPointerPermissions,
    /// A connector for the single output of a pull bar. Never sent to the peer.
    pub preferred_output: Option<String>,
    /// Request a binding on every eligible output, even when only one is connected.
    pub each_output: bool,
}

/// The real path of a component's private `config`. Only a regular file is
/// allowed, because a directory would show the component its other files.
/// None is a `~/` path with nothing there: a shared profile cannot know that
/// each user has the file, so the component starts with its own defaults.
pub fn resolve_component_config(path: &std::path::Path) -> std::io::Result<Option<PathBuf>> {
    resolve_from(path, std::env::var_os("HOME").as_deref())
}

pub(crate) fn resolve_from(
    path: &std::path::Path,
    home: Option<&std::ffi::OsStr>,
) -> std::io::Result<Option<PathBuf>> {
    let expanded = crate::home_path::expand_from(path, home)?;
    if crate::is_home_relative(path)
        && let Err(error) = expanded.symlink_metadata()
        && error.kind() == std::io::ErrorKind::NotFound
    {
        return Ok(None);
    }
    let path = expanded.canonicalize()?;
    if path.metadata()?.is_file() {
        Ok(Some(path))
    } else {
        Err(std::io::Error::other(
            "component config is not a regular file",
        ))
    }
}

fn invalid(message: &str) -> DesktopProfileError {
    DesktopProfileError::Schema(format!("shell component: {message}"))
}

pub(crate) const IDENTITY: &str =
    "identity must be 1..64 ASCII letters, digits, hyphens or underscores";

/// The operator's name for a launched role, the node's first argument.
pub(crate) fn identity(node: &KdlNode) -> Option<&str> {
    node.get(0)
        .and_then(|value| value.as_string())
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
}

pub(crate) fn parse(node: &KdlNode) -> Result<ShellComponentConfig, DesktopProfileError> {
    if node.ty().is_some()
        || node.entries().len() != 2
        || node
            .entries()
            .iter()
            .any(|entry| entry.ty().is_some() || entry.name().is_some())
    {
        return Err(invalid("requires untyped positional identity and role"));
    }
    let id = identity(node).ok_or_else(|| invalid(IDENTITY))?;
    let role = match node.get(1).and_then(|value| value.as_string()) {
        Some("bar") => ShellComponentRole::Bar,
        Some("application-launcher") => ShellComponentRole::ApplicationLauncher,
        Some("dock") => ShellComponentRole::Dock,
        Some("edge") => ShellComponentRole::Edge,
        Some("descriptor") => ShellComponentRole::Descriptor,
        _ => return Err(invalid("unsupported role")),
    };
    let children = node
        .children()
        .ok_or_else(|| invalid("requires executable settings"))?;
    let mut executable = None;
    let mut config = None;
    let mut gpu = None;
    let mut reservation = None;
    let mut transport = None;
    let mut services = None;
    let mut service_actions = None;
    let mut pointer = [None; 3];
    let mut preferred_output = None;
    let mut each_output = false;
    for child in children.nodes() {
        match child.name().value() {
            "executable" if executable.is_none() => {
                executable = Some(
                    crate::session_candidate::component_arguments(child, 1)?
                        .remove(0)
                        .into(),
                );
            }
            "config" if config.is_none() => {
                config = Some(crate::session_candidate::component_config(child)?);
            }
            "transport" if transport.is_none() => {
                if child.ty().is_some()
                    || child.children().is_some()
                    || child.entries().len() != 1
                    || child.entries()[0].ty().is_some()
                    || child.entries()[0].name().is_some()
                {
                    return Err(invalid("transport requires one untyped positional wire"));
                }
                transport = Some(
                    child
                        .get(0)
                        .and_then(|value| value.as_string())
                        .ok_or_else(|| invalid("transport must be 9p2000.L"))
                        .and_then(|value| ShellTransportSelection::parse(value).map_err(invalid))?,
                );
            }
            "reservation" if reservation.is_none() => {
                reservation = Some(parse_reservation(child)?);
            }
            "services" if services.is_none() => {
                services = Some(crate::service_providers::parse_grants(child)?);
            }
            "service-actions" if service_actions.is_none() => {
                service_actions = Some(crate::service_providers::parse_actions(child)?);
            }
            "outputs" if role == ShellComponentRole::Bar && !each_output => {
                if !cfg!(feature = "experimental-output-bindings") {
                    return Err(invalid("outputs requires experimental-output-bindings"));
                }
                let [entry] = child.entries() else {
                    return Err(invalid("outputs requires one positional selector"));
                };
                if child.ty().is_some()
                    || child.children().is_some()
                    || entry.name().is_some()
                    || entry.ty().is_some()
                    || entry.value().as_string() != Some("each")
                {
                    return Err(invalid(r#"expected outputs "each""#));
                }
                each_output = true;
            }
            "output" if role == ShellComponentRole::Bar && preferred_output.is_none() => {
                let [entry] = child.entries() else {
                    return Err(invalid("output requires one connector name"));
                };
                if child.ty().is_some()
                    || child.children().is_some()
                    || entry.name().is_some()
                    || entry.ty().is_some()
                {
                    return Err(invalid("output requires one untyped connector name"));
                }
                let name = entry
                    .value()
                    .as_string()
                    .filter(|name| crate::output_candidate::valid_desktop_output_connector(name))
                    .ok_or_else(|| invalid("invalid output connector name"))?;
                preferred_output = Some(name.to_owned());
            }
            "pointer-hover" if pointer[0].is_none() => pointer[0] = Some(parse_switch(child)?),
            "pointer-press" if pointer[1].is_none() => pointer[1] = Some(parse_switch(child)?),
            "pointer-drag" if pointer[2].is_none() => pointer[2] = Some(parse_switch(child)?),
            "gpu" if gpu.is_none() => {
                if child.ty().is_some()
                    || child.children().is_some()
                    || child.entries().len() != 1
                    || child.entries()[0].ty().is_some()
                    || child.entries()[0].name().is_some()
                {
                    return Err(invalid("gpu requires one untyped positional mode"));
                }
                gpu = Some(match child.get(0).and_then(|value| value.as_string()) {
                    Some("denied") => ShellGpuMode::Denied,
                    Some("direct") => ShellGpuMode::Direct,
                    _ => return Err(invalid("gpu must be denied or direct")),
                });
            }
            _ => return Err(invalid("unknown or repeated setting")),
        }
    }
    if each_output && preferred_output.is_some() {
        return Err(invalid("output and outputs are mutually exclusive"));
    }
    if role == ShellComponentRole::ApplicationLauncher && reservation.is_some() {
        return Err(invalid(
            "transient launcher cannot reserve a persistent edge",
        ));
    }
    if role == ShellComponentRole::Descriptor && services.is_some() {
        return Err(invalid("descriptor components cannot read services"));
    }
    let [hover, press, drag] = pointer.map(|value| value.unwrap_or(false));
    if role != ShellComponentRole::Bar && (hover || press || drag) {
        return Err(invalid("only a bar can receive pointer events"));
    }
    let services = services.unwrap_or_default();
    let service_actions = service_actions.unwrap_or_default();
    if service_actions.iter().any(|name| !services.contains(name)) {
        return Err(invalid("service-actions names a service it cannot read"));
    }
    Ok(ShellComponentConfig {
        id: id.to_owned(),
        role,
        executable: executable.ok_or_else(|| invalid("executable is required"))?,
        config,
        gpu: gpu.unwrap_or_default(),
        reservation,
        transport: transport.unwrap_or_default(),
        services,
        service_actions,
        pointer: ShellPointerPermissions { hover, press, drag },
        preferred_output,
        each_output,
    })
}

fn parse_switch(node: &KdlNode) -> Result<bool, DesktopProfileError> {
    match node.entries() {
        [entry]
            if node.ty().is_none()
                && node.children().is_none()
                && entry.ty().is_none()
                && entry.name().is_none() =>
        {
            entry.value().as_bool()
        }
        _ => None,
    }
    .ok_or_else(|| invalid("a pointer setting requires #true or #false"))
}

fn parse_reservation(node: &KdlNode) -> Result<ShellComponentReservation, DesktopProfileError> {
    if node.ty().is_some()
        || node.children().is_some()
        || node.entries().len() != 2
        || node
            .entries()
            .iter()
            .any(|entry| entry.ty().is_some() || entry.name().is_some())
    {
        return Err(invalid("reservation requires an edge and a thickness"));
    }
    let edge = match node.get(0).and_then(|v| v.as_string()) {
        Some("top") => ShellComponentEdge::Top,
        Some("bottom") => ShellComponentEdge::Bottom,
        Some("left") => ShellComponentEdge::Left,
        Some("right") => ShellComponentEdge::Right,
        _ => return Err(invalid("unsupported reservation edge")),
    };
    let max_thickness = node
        .get(1)
        .and_then(|v| v.as_integer())
        .and_then(|v| u16::try_from(v).ok())
        .filter(|v| (1..=512).contains(v))
        .ok_or_else(|| invalid("reservation thickness must be in 1..512"))?;
    Ok(ShellComponentReservation {
        edge,
        max_thickness,
    })
}

/// Validate the complete selected inventory before endpoints or resources exist.
pub fn validate_shell_component_reservations(
    components: &[ShellComponentConfig],
) -> Result<(), DesktopProfileError> {
    if let Some(descriptor) = components
        .iter()
        .find(|c| c.role == ShellComponentRole::Descriptor)
    {
        if components.len() != 1 {
            return Err(invalid(
                "descriptor authority cannot be combined with content components",
            ));
        }
        if descriptor.reservation.is_some() {
            return Err(invalid(
                "descriptor reservations use the shell panel allowance",
            ));
        }
    }
    let explicit = components
        .iter()
        .any(|c| matches!(c.role, ShellComponentRole::Dock | ShellComponentRole::Edge));
    let mut occupied = [false; 4];
    for component in components {
        if component.role == ShellComponentRole::ApplicationLauncher {
            if component.reservation.is_some() {
                return Err(invalid(
                    "transient launcher cannot reserve a persistent edge",
                ));
            }
            continue;
        }
        if component.role == ShellComponentRole::Edge && component.gpu != ShellGpuMode::Denied {
            return Err(invalid("edge providers require CPU images"));
        }
        if explicit && component.reservation.is_none() {
            return Err(invalid(
                "dock or edge selection requires explicit persistent edge reservations",
            ));
        }
        if let Some(reservation) = component.reservation {
            if !(1..=512).contains(&reservation.max_thickness) {
                return Err(invalid("reservation thickness must be in 1..512"));
            }
            let slot = usize::from(reservation.edge.wire() - 1);
            if occupied[slot] {
                return Err(invalid("persistent component edges conflict"));
            }
            occupied[slot] = true;
        }
    }
    Ok(())
}
