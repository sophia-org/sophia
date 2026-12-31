//! Host service providers, and the components that may read them (t110).
//!
//! ```kdl
//! session {
//!     service-provider "host-facts" "system" {
//!         executable "/absolute/path/to/provider"
//!     }
//!     shell-component "panel" "bar" {
//!         executable "/absolute/path/to/bar"
//!         services "system"
//!     }
//! }
//! ```
//!
//! Everything is denied unless named here. See `docs/sophia-service-files.md`.
use std::path::PathBuf;

use kdl::KdlNode;

use crate::shell_components::{IDENTITY, identity};
use crate::{DesktopComponents, DesktopProfileError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServiceName {
    System,
    Battery,
    Volume,
    Network,
    Session,
    /// The session's one theme file.
    Theme,
    /// The component's own `config` file.
    Settings,
}

impl ServiceName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Battery => "battery",
            Self::Volume => "volume",
            Self::Network => "network",
            Self::Session => "session",
            Self::Theme => "theme",
            Self::Settings => "settings",
        }
    }

    /// Session supplies these itself, and only to shell components.
    pub const fn supplied_by_session(self) -> bool {
        matches!(self, Self::Session | Self::Theme | Self::Settings)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceProviderConfig {
    pub id: String,
    pub service: ServiceName,
    pub executable: PathBuf,
}

fn invalid(message: &str) -> DesktopProfileError {
    DesktopProfileError::Schema(format!("service provider: {message}"))
}

/// Every argument is an untyped, unnamed value.
fn positional(node: &KdlNode) -> bool {
    node.ty().is_none()
        && node
            .entries()
            .iter()
            .all(|entry| entry.ty().is_none() && entry.name().is_none())
}

fn service(value: Option<&str>) -> Result<ServiceName, DesktopProfileError> {
    match value {
        Some("system") => Ok(ServiceName::System),
        Some("battery") => Ok(ServiceName::Battery),
        Some("volume") => Ok(ServiceName::Volume),
        Some("network") => Ok(ServiceName::Network),
        Some("session") => Ok(ServiceName::Session),
        Some("theme") => Ok(ServiceName::Theme),
        Some("settings") => Ok(ServiceName::Settings),
        _ => Err(invalid("unknown service")),
    }
}

pub(crate) fn parse(node: &KdlNode) -> Result<ServiceProviderConfig, DesktopProfileError> {
    if !positional(node) || node.entries().len() != 2 {
        return Err(invalid("requires an identity and one service"));
    }
    let id = identity(node).ok_or_else(|| invalid(IDENTITY))?;
    let service = service(node.get(1).and_then(|value| value.as_string()))?;
    if service.supplied_by_session() {
        return Err(invalid("Session supplies this service itself"));
    }
    let executable = match node.children().map(|children| children.nodes()) {
        Some([child]) if child.name().value() == "executable" => {
            crate::session_candidate::component_arguments(child, 1)?.remove(0)
        }
        _ => return Err(invalid("requires an executable and no other setting")),
    };
    Ok(ServiceProviderConfig {
        id: id.to_owned(),
        service,
        executable: executable.into(),
    })
}

/// A component's `service-actions` setting. Reading a service does not allow
/// changing it.
pub(crate) fn parse_actions(node: &KdlNode) -> Result<Vec<ServiceName>, DesktopProfileError> {
    let services = parse_grants(node)?;
    if services
        .iter()
        .any(|name| !matches!(name, ServiceName::Volume | ServiceName::Session))
    {
        return Err(invalid("service-actions names a service without actions"));
    }
    Ok(services)
}

/// A component's `services` setting.
pub(crate) fn parse_grants(node: &KdlNode) -> Result<Vec<ServiceName>, DesktopProfileError> {
    if !positional(node) || node.children().is_some() || node.entries().is_empty() {
        return Err(invalid("services requires one or more names"));
    }
    let mut services = Vec::new();
    for entry in node.entries() {
        let service = service(entry.value().as_string())?;
        if services.contains(&service) {
            return Err(invalid("repeated service name"));
        }
        services.push(service);
    }
    Ok(services)
}

pub(crate) fn validate_grants(components: &DesktopComponents) -> Result<(), DesktopProfileError> {
    let provided = |service| {
        components
            .service_providers
            .iter()
            .any(|provider| provider.service == service)
    };
    for component in &components.shell_components {
        for service in &component.services {
            match service {
                ServiceName::Theme if components.theme.is_none() => {
                    return Err(invalid("a component reads theme, but no theme is set"));
                }
                ServiceName::Settings if component.config.is_none() => {
                    return Err(invalid("a component reads settings without a config"));
                }
                service if service.supplied_by_session() || provided(*service) => {}
                _ => return Err(invalid("a component reads a service with no provider")),
            }
        }
    }
    Ok(())
}
