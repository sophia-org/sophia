mod wallpaper;
pub use wallpaper::{
    DesktopWallpaper, WALLPAPER_SETTINGS_MAX_BYTES, WallpaperMode, parse_wallpaper_settings,
};

use kdl::{KdlDocument, KdlNode};

use crate::{
    ConfigDigest, ConfigGeneration, DesktopAuthority, DesktopAuthorityCandidate,
    DesktopProfileError,
};

pub const DESKTOP_SESSION_MAX_APPLICATION_NAME_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DesktopControlAccess {
    #[default]
    Disabled,
    HostAdmin,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DesktopInspectionAccess {
    #[default]
    Disabled,
    HostAdmin,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopSessionCandidate {
    pub generation: ConfigGeneration,
    pub digest: ConfigDigest,
    pub terminal: Option<String>,
    pub browser: Option<String>,
    pub application_catalog: Option<String>,
    pub startup: Option<Vec<String>>,
    pub logout_enabled: Option<bool>,
    pub control: DesktopControlAccess,
    pub inspection: DesktopInspectionAccess,
    /// None without the entry. A wrong one is kept as its reason.
    pub agent_access: Option<Result<crate::AgentAccessConfig, String>>,
    /// The application that asks for passphrases. As above, a wrong entry is its reason.
    pub passphrase: Option<Result<String, String>>,
    pub wallpapers: Vec<DesktopWallpaper>,
    /// The selected profile may opt in to the user's wallpaper settings.
    pub user_wallpaper: bool,
    pub components: crate::DesktopComponents,
    pub applications: Vec<crate::DesktopApplication>,
    /// Exact udev ID_PATH values; output exclusions do not imply GPU admission.
    pub excluded_gpus: std::collections::BTreeSet<String>,
}

pub fn valid_desktop_gpu_identity(identity: &str) -> bool {
    !identity.is_empty()
        && identity.len() <= 256
        && identity
            .split_once('-')
            .is_some_and(|(kind, path)| !kind.is_empty() && !path.is_empty())
        && identity.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'+')
        })
}

fn excluded_gpu(node: &KdlNode) -> Result<String, DesktopProfileError> {
    if node.entries().len() != 1
        || node.children().is_some()
        || node.ty().is_some()
        || node.entries()[0].name().is_some()
        || node.entries()[0].ty().is_some()
    {
        return Err(schema_error(
            "exclude-gpu requires one untyped ID_PATH string",
        ));
    }
    node.get(0)
        .and_then(|value| value.as_string())
        .filter(|identity| valid_desktop_gpu_identity(identity))
        .map(str::to_owned)
        .ok_or_else(|| {
            schema_error("exclude-gpu requires a stable udev ID_PATH, not a device node")
        })
}

fn schema_error(message: impl Into<String>) -> DesktopProfileError {
    DesktopProfileError::Schema(format!("session candidate: {}", message.into()))
}

fn single_node(encoded: &str) -> Result<KdlNode, DesktopProfileError> {
    let document = KdlDocument::parse_v2(encoded)
        .map_err(|error| schema_error(format!("invalid staged value: {error}")))?;
    if document.nodes().len() != 1 {
        return Err(schema_error("staged value must contain exactly one node"));
    }
    Ok(document.nodes()[0].clone())
}

fn application_names(
    node: &KdlNode,
    setting: &str,
    maximum: usize,
) -> Result<Vec<String>, DesktopProfileError> {
    if (node.entries().is_empty() && setting != "startup")
        || node.entries().len() > maximum
        || node.children().is_some()
        || node.ty().is_some()
    {
        return Err(schema_error(format!(
            "{setting} requires at most {maximum} application identities"
        )));
    }
    let mut names = Vec::new();
    for entry in node.entries() {
        if entry.name().is_some() || entry.ty().is_some() {
            return Err(schema_error(format!(
                "{setting} requires untyped positional identities"
            )));
        }
        let name = entry
            .value()
            .as_string()
            .filter(|name| {
                !name.is_empty() && name.len() <= DESKTOP_SESSION_MAX_APPLICATION_NAME_BYTES
            })
            .ok_or_else(|| schema_error(format!("{setting} application identity is invalid")))?;
        if !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return Err(schema_error(format!(
                "{setting} application identity contains unsupported characters"
            )));
        }
        if names.iter().any(|previous| previous == name) {
            return Err(schema_error(format!(
                "{setting} repeats an application identity"
            )));
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

pub(crate) fn application_name(
    node: &KdlNode,
    setting: &str,
) -> Result<String, DesktopProfileError> {
    Ok(application_names(node, setting, 1)?.remove(0))
}

/// `passphrase application="NAME"`
fn passphrase(node: &KdlNode) -> Result<String, String> {
    let only = |entry: &&kdl::KdlEntry| {
        entry.name().map(|name| name.value()) == Some("application") && entry.ty().is_none()
    };
    let entry = match node.entries() {
        [entry] if node.children().is_none() && node.ty().is_none() => Some(entry).filter(only),
        _ => None,
    };
    let entry = entry.ok_or("it takes application=\"NAME\" and nothing else")?;
    let mut named = KdlNode::new("passphrase");
    named.push(entry.value().clone());
    application_name(&named, "passphrase").map_err(|error| error.to_string())
}

fn logout_enabled(node: &KdlNode) -> Result<bool, DesktopProfileError> {
    if node.entries().len() != 1 || node.children().is_some() || node.ty().is_some() {
        return Err(schema_error("logout requires one boolean"));
    }
    node.get(0)
        .and_then(|value| value.as_bool())
        .ok_or_else(|| schema_error("logout requires one boolean"))
}

pub(crate) fn component_arguments(
    node: &KdlNode,
    maximum: usize,
) -> Result<Vec<String>, DesktopProfileError> {
    let arguments = component_strings(node, maximum)?;
    if !std::path::Path::new(&arguments[0]).is_absolute() {
        return Err(schema_error("component path must be absolute"));
    }
    Ok(arguments)
}

/// A private settings file, which unlike a program may lie below the home
/// directory of whoever logs in.
pub(crate) fn component_config(node: &KdlNode) -> Result<std::path::PathBuf, DesktopProfileError> {
    let path = std::path::PathBuf::from(component_strings(node, 1)?.remove(0));
    if !crate::home_path::absolute_or_home(&path) {
        return Err(schema_error(
            "component config must be an absolute path or start with ~/",
        ));
    }
    Ok(path)
}

fn component_strings(node: &KdlNode, maximum: usize) -> Result<Vec<String>, DesktopProfileError> {
    if node.entries().is_empty()
        || node.entries().len() > maximum
        || node.children().is_some()
        || node.ty().is_some()
    {
        return Err(schema_error(
            "component requires an absolute path and bounded arguments",
        ));
    }
    let mut arguments = Vec::with_capacity(node.entries().len());
    for entry in node.entries() {
        let value = entry
            .value()
            .as_string()
            .filter(|value| {
                value.len() <= crate::SOPHIA_CONFIG_MAX_ARGUMENT_BYTES
                    && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| {
                schema_error("component arguments must be bounded strings without controls")
            })?;
        if entry.name().is_some() || entry.ty().is_some() {
            return Err(schema_error(
                "component arguments must be positional and untyped",
            ));
        }
        arguments.push(value.to_owned());
    }
    Ok(arguments)
}

pub fn prepare_desktop_session_candidate(
    candidate: &DesktopAuthorityCandidate,
) -> Result<DesktopSessionCandidate, DesktopProfileError> {
    if candidate.authority != DesktopAuthority::Session {
        return Err(schema_error("candidate crossed its authority boundary"));
    }
    let mut prepared = DesktopSessionCandidate {
        generation: candidate.generation,
        digest: candidate.digest,
        terminal: None,
        browser: None,
        application_catalog: None,
        startup: None,
        logout_enabled: None,
        control: DesktopControlAccess::Disabled,
        inspection: DesktopInspectionAccess::Disabled,
        agent_access: None,
        passphrase: None,
        wallpapers: Vec::new(),
        user_wallpaper: false,
        components: crate::DesktopComponents::default(),
        applications: Vec::new(),
        excluded_gpus: std::collections::BTreeSet::new(),
    };
    for value in &candidate.values {
        let node = single_node(&value.encoded)?;
        match node.name().value() {
            "wallpaper" => wallpaper::add(&mut prepared.wallpapers, &node)?,
            "user-wallpaper" => prepared.user_wallpaper = wallpaper::opt_in(&node)?,
            "exclude-gpu" => {
                if prepared.excluded_gpus.len() >= 16
                    || !prepared.excluded_gpus.insert(excluded_gpu(&node)?)
                {
                    return Err(schema_error(
                        "GPU exclusions must be unique and bounded to sixteen identities",
                    ));
                }
            }
            "application" => {
                let application =
                    crate::application_command::parse_application(&node, &value.provenance)?;
                if prepared.applications.len() >= crate::SOPHIA_CONFIG_MAX_APPLICATIONS
                    || prepared
                        .applications
                        .iter()
                        .any(|old| old.name == application.name)
                {
                    return Err(schema_error(
                        "duplicate or excessive application registry entries",
                    ));
                }
                prepared.applications.push(application);
            }
            "terminal" => prepared.terminal = Some(application_name(&node, "terminal")?),
            "browser" => prepared.browser = Some(application_name(&node, "browser")?),
            "application-catalog" => {
                prepared.application_catalog = Some(application_name(&node, "application-catalog")?)
            }
            "startup" => {
                prepared.startup = Some(application_names(
                    &node,
                    "startup",
                    crate::SOPHIA_CONFIG_MAX_APPLICATIONS,
                )?)
            }
            "logout" => prepared.logout_enabled = Some(logout_enabled(&node)?),
            "window-manager" => {
                let mut arguments = component_arguments(&node, crate::SOPHIA_CONFIG_MAX_ARGUMENTS)?;
                prepared.components.window_manager = Some(crate::ExternalWmConfig {
                    executable: arguments.remove(0).into(),
                    arguments,
                    interface: crate::ExternalWmInterface::SophiaWmV1,
                });
            }
            "shell-client" | "shell-config" => {
                return Err(schema_error(
                    "shell-client and shell-config are retired; use an explicit shell-component",
                ));
            }
            "shell-component" => {
                let component = crate::shell_components::parse(&node)?;
                let components = &mut prepared.components.shell_components;
                if components.len() >= crate::MAX_SHELL_COMPONENTS
                    || components
                        .iter()
                        .any(|old| old.id == component.id || old.role == component.role)
                {
                    return Err(schema_error(
                        "duplicate shell component identity, exclusive role or excessive component count",
                    ));
                }
                components.push(component);
            }
            "lock-provider" => {
                if prepared.components.lock_provider.is_some() {
                    return Err(schema_error("at most one lock-provider"));
                }
                prepared.components.lock_provider = Some(crate::lock_provider::parse(&node)?);
            }
            "service-provider" => {
                let provider = crate::service_providers::parse(&node)?;
                let providers = &mut prepared.components.service_providers;
                if providers
                    .iter()
                    .any(|old| old.id == provider.id || old.service == provider.service)
                {
                    return Err(schema_error(
                        "duplicate service provider identity, or two providers for one service",
                    ));
                }
                providers.push(provider);
            }
            "theme" => {
                if prepared.components.theme.is_some() {
                    return Err(schema_error("at most one theme"));
                }
                let path = component_arguments(&node, 1)?.remove(0);
                prepared.components.theme = Some(path.into());
            }
            "control" => {
                if node.entries().len() != 1 || node.children().is_some() || node.ty().is_some() {
                    return Err(schema_error("control requires one access mode"));
                }
                prepared.control = match node.get(0).and_then(|value| value.as_string()) {
                    Some("disabled") => DesktopControlAccess::Disabled,
                    Some("host-admin") => DesktopControlAccess::HostAdmin,
                    _ => return Err(schema_error("control must be disabled or host-admin")),
                };
            }
            "agent-access" => prepared.agent_access = Some(crate::agent_access::parse(&node)),
            "passphrase" => prepared.passphrase = Some(passphrase(&node)),
            "inspection" => {
                if node.entries().len() != 1
                    || node.children().is_some()
                    || node.ty().is_some()
                    || node.entries()[0].name().is_some()
                    || node.entries()[0].ty().is_some()
                {
                    return Err(schema_error("inspection requires one untyped access mode"));
                }
                prepared.inspection = match node.get(0).and_then(|value| value.as_string()) {
                    Some("disabled") => DesktopInspectionAccess::Disabled,
                    Some("host-admin") => DesktopInspectionAccess::HostAdmin,
                    _ => return Err(schema_error("inspection must be disabled or host-admin")),
                };
            }
            _ => return Err(schema_error("candidate contains a non-session setting")),
        }
    }
    crate::validate_shell_component_reservations(&prepared.components.shell_components)?;
    crate::service_providers::validate_grants(&prepared.components)?;
    Ok(prepared)
}
