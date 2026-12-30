//! The host files that a `battery` provider may read on Linux (t110): a fixed
//! list for each system battery and charger, and nothing else beneath `/sys`.
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

use sophia_runtime::{ProtectionDomainSpec, ProtectionFilesystemManifest, ProtectionPath};

pub(super) const SUPPLIES: &str = "/sys/class/power_supply";
/// Far more than any laptop has.
const MAX_SUPPLIES: usize = 16;
const BATTERY: [&str; 14] = [
    "type",
    "scope",
    "present",
    "status",
    "capacity",
    "energy_now",
    "energy_full",
    "charge_now",
    "charge_full",
    "voltage_now",
    "time_to_empty_now",
    "time_to_empty_avg",
    "time_to_full_now",
    "time_to_full_avg",
];
const CHARGER: [&str; 3] = ["type", "scope", "online"];

/// The files to bind, or none when the host has no battery of its own. Those of
/// mice, headsets and other devices are left out.
fn files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(root) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut supplies = entries
        .map(|entry| Ok(entry?.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    supplies.sort();
    if supplies.len() > MAX_SUPPLIES {
        return Err(Error::other("too many power supplies"));
    }
    let (mut files, mut batteries) = (Vec::new(), 0);
    for supply in supplies {
        let read = |name| match std::fs::read_to_string(supply.join(name)) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
            text => text,
        };
        if read("scope")?.trim() == "Device" {
            continue;
        }
        let names = if read("type")?.trim() == "Battery" {
            batteries += 1;
            &BATTERY[..]
        } else {
            &CHARGER[..]
        };
        files.extend(
            names
                .iter()
                .map(|name| supply.join(name))
                .filter(|path| path.exists()),
        );
    }
    if batteries == 0 {
        files.clear();
    }
    Ok(files)
}

/// Adds the files at their usual paths. A host without a battery gets an empty
/// directory in their place. A provider that finds no directory at all was given
/// no access, and must not report that there is no battery.
pub(super) fn grant(
    domain: ProtectionDomainSpec,
    root: &Path,
) -> Result<ProtectionDomainSpec, String> {
    let files = files(root).map_err(|error| error.to_string())?;
    if files.is_empty() {
        return domain
            .read_only_filesystem(SUPPLIES, ProtectionFilesystemManifest::new())
            .map_err(|error| error.to_string());
    }
    files.into_iter().try_fold(domain, |domain, source| {
        let name = source.strip_prefix(root).map_err(|e| e.to_string())?;
        let destination = Path::new(SUPPLIES).join(name);
        domain
            .path(ProtectionPath::read_only_at(&source, destination))
            .map_err(|error| error.to_string())
    })
}

#[path = "../../../tests/support/service_provider_battery.rs"]
mod tests;
