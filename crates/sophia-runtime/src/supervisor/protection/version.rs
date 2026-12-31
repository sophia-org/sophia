use super::{Command, OsStr, ProtectionDomainLaunchError};

pub fn bubblewrap_version(path: impl AsRef<OsStr>) -> Result<String, ProtectionDomainLaunchError> {
    bubblewrap_version_prepared(path.as_ref(), |_| {})
}

pub(super) fn bubblewrap_version_prepared(
    path: &OsStr,
    prepare_host: fn(&mut Command),
) -> Result<String, ProtectionDomainLaunchError> {
    let mut command = Command::new(path);
    command.arg("--version");
    prepare_host(&mut command);
    let output = command
        .output()
        .map_err(|error| ProtectionDomainLaunchError::Spawn(error.to_string()))?;
    if !output.status.success() {
        return Err(ProtectionDomainLaunchError::Spawn(
            "bubblewrap --version failed".to_owned(),
        ));
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_owned())
        .map_err(|error| ProtectionDomainLaunchError::InvalidStatus(error.to_string()))
}

pub(super) fn parse_bubblewrap_version(value: &str) -> Option<(u32, u32, u32)> {
    let version = value.strip_prefix("bubblewrap ")?.trim();
    let mut components = version.split('.');
    let major = components.next()?.parse().ok()?;
    let minor = components.next()?.parse().ok()?;
    let patch = components.next()?.parse().ok()?;
    if components.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}
