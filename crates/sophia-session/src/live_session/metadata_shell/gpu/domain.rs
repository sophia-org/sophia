//! Check the mounted device before a direct component or isolated peer runs.

use sophia_backend_live::LiveRenderDeviceIdentitySnapshot;
use sophia_runtime::{ProcessLaunchSpec, ProtectionPath};
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::Path;

use super as gpu;

const INVENTORY_BOUND: usize = 64;
const OBSERVATION_ENV: &str = "SOPHIA_GPU_PROOF_OBSERVATION_ID";
const NODE_DEV_ENV: &str = "SOPHIA_GPU_PROOF_NODE_DEV";
const NODE_INO_ENV: &str = "SOPHIA_GPU_PROOF_NODE_INO";
pub(crate) const FILE_SOCKET_ENV: &str = "SOPHIA_SHELL_9P_SOCKET";
pub(crate) const RETIRED_SOCKET_ENV: &str = "SOPHIA_SHELL_SOCKET";

pub(crate) fn validate_input(path: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !path.is_absolute() || !path.is_file() {
        return Err(format!("{name} must be an absolute file").into());
    }
    Ok(())
}

/// The namespace launcher binds the command it runs. Keep the original executable
/// available read-only when the command becomes the Session's observer.
pub(super) fn prepare(
    mut spec: ProcessLaunchSpec,
    device: &LiveRenderDeviceIdentitySnapshot,
) -> Result<ProcessLaunchSpec, Box<dyn std::error::Error>> {
    // The supervisor will validate the observer as its program. Do not
    // turn an invalid client directory into a read-only tree mount.
    validate_input(Path::new(&spec.program), "shell client")?;
    let mut id = [0_u8; 16];
    if rustix::rand::getrandom(&mut id, rustix::rand::GetRandomFlags::empty())? != id.len() {
        return Err("GPU observation identity was incomplete".into());
    }
    let client = std::mem::replace(&mut spec.program, std::env::current_exe()?.into_os_string());
    let domain = spec
        .protection_domain
        .take()
        .ok_or("missing GPU protection domain")?
        .path(ProtectionPath::read_only(&client))?;
    let args = std::mem::take(&mut spec.args);
    spec = spec
        .protection_domain(domain)
        .arg("sophia-shell-gpu-proof-exec")
        .arg(prefixed("--client=", client))
        .env(OBSERVATION_ENV, format!("{:032x}", u128::from_be_bytes(id)))
        .env(NODE_DEV_ENV, device.device.to_string())
        .env(NODE_INO_ENV, device.inode.to_string());
    for arg in args {
        spec = spec.arg(prefixed("--client-arg=", arg));
    }
    Ok(spec)
}

fn prefixed(prefix: &str, value: OsString) -> OsString {
    let mut argument = OsString::from(prefix);
    argument.push(value);
    argument
}

pub(crate) fn observation(spec: &ProcessLaunchSpec) -> Option<&str> {
    spec.environment
        .iter()
        .find(|(name, _)| name == OBSERVATION_ENV)?
        .1
        .to_str()
}

/// Exec preserves the protected PID, namespace and authentication relay.
pub fn exec_client(client: &Path, args: &[OsString]) -> Result<(), Box<dyn std::error::Error>> {
    validate_input(client, "shell client")?;
    let observation = std::env::var(OBSERVATION_ENV)?;
    if observation.len() != 32
        || !observation
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("GPU proof child lacks its bounded observation identity".into());
    }
    if std::env::var(gpu::GPU_MODE_ENV).as_deref() != Ok("direct") {
        return Err("GPU proof child requires the direct grant".into());
    }
    let epoch = number(gpu::GPU_GRANT_EPOCH_ENV)?;
    let major = u32::try_from(number(gpu::GPU_DEVICE_MAJOR_ENV)?)?;
    let minor = u32::try_from(number(gpu::GPU_DEVICE_MINOR_ENV)?)?;
    if epoch == 0 {
        return Err("GPU proof child requires a nonzero grant epoch".into());
    }
    let node = format!("/dev/dri/renderD{minor}");
    if std::env::var(gpu::GPU_RENDER_NODE_ENV).as_deref() != Ok(node.as_str()) {
        return Err("GPU proof child render path disagrees with grant".into());
    }
    // The mount must still identify the device admitted by the parent.
    // A replacement node can have the same DRM major and minor.
    inspect(
        Path::new("/"),
        &node,
        major,
        minor,
        number(NODE_DEV_ENV)?,
        number(NODE_INO_ENV)?,
    )?;
    for key in ["DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        if std::env::var_os(key).is_some() {
            return Err("GPU proof child inherited display credentials".into());
        }
    }
    // The client's one endpoint is the 9P export; the retired socket variable
    // is refused rather than ignored, so no client can select that wire here.
    if std::env::var_os(RETIRED_SOCKET_ENV).is_some() {
        return Err("GPU proof child was given the retired shell socket".into());
    }
    if !std::env::var_os(FILE_SOCKET_ENV).is_some_and(|path| Path::new(&path).is_absolute()) {
        return Err("GPU proof child lacks its absolute 9P shell endpoint".into());
    }
    // This locator is not an authentication verdict. The client must still
    // authenticate through the inherited relay and attach an afid.
    let launch_fd: i32 = std::env::var(sophia_runtime::LAUNCH_AUTH_FD_ENV)?.parse()?;
    drop(sophia_runtime::inherited_launch_channel()?);
    inspect_fds(Path::new("/proc/self/fd"), Some(launch_fd))?;
    crate::session_println!(
        "sophia_shell_gpu_domain schema=1 status=observed observation_id={} grant_epoch={} device_major={} device_minor={} dri_entries=1 device_inventory=bounded input_absent=true x11_socket_dir_absent=true user_runtime_dir_absent=true display_environment_absent=true inherited_devices=none inherited_sockets=launch-auth-only",
        observation,
        epoch,
        major,
        minor,
    );
    std::io::stdout().flush()?;
    Err(std::process::Command::new(client)
        .args(args)
        .env_remove(OBSERVATION_ENV)
        .env_remove(NODE_DEV_ENV)
        .env_remove(NODE_INO_ENV)
        .exec()
        .into())
}

fn number(key: &str) -> Result<u64, Box<dyn std::error::Error>> {
    let raw = std::env::var(key)?;
    let value: u64 = raw.parse()?;
    if value.to_string() != raw {
        return Err("GPU proof identity is not canonical".into());
    }
    Ok(value)
}

fn inspect(
    root: &Path,
    node: &str,
    major: u32,
    minor: u32,
    device: u64,
    inode: u64,
) -> std::io::Result<()> {
    let node = root.join(node.trim_start_matches('/'));
    let metadata = fs::symlink_metadata(&node)?;
    if !metadata.file_type().is_char_device()
        || metadata.dev() != device
        || metadata.ino() != inode
        || rustix::fs::major(metadata.rdev()) != major
        || rustix::fs::minor(metadata.rdev()) != minor
    {
        return Err(refusal("GPU proof selected device identity changed"));
    }
    let entries = fs::read_dir(root.join("dev/dri"))?
        .take(2)
        .collect::<Result<Vec<_>, _>>()?;
    if entries.len() != 1 || entries[0].path() != node {
        return Err(refusal("GPU proof exposes extra DRM entries"));
    }
    for path in ["dev/input", "tmp/.X11-unix", "run/user"] {
        match fs::symlink_metadata(root.join(path)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(_) => return Err(refusal("GPU proof exposes input or display paths")),
        }
    }
    let mut remaining = INVENTORY_BOUND;
    inspect_devices(&root.join("dev"), &node, &mut remaining)
}

fn inspect_devices(path: &Path, selected: &Path, remaining: &mut usize) -> std::io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        *remaining = remaining
            .checked_sub(1)
            .ok_or_else(|| refusal("GPU proof device inventory exceeded bound"))?;
        let metadata = fs::symlink_metadata(entry.path())?;
        let kind = metadata.file_type();
        if kind.is_dir() {
            inspect_devices(&entry.path(), selected, remaining)?;
        } else if kind.is_block_device()
            || (kind.is_char_device()
                && entry.path() != selected
                && !generic_device(metadata.rdev()))
        {
            return Err(refusal("GPU proof exposes an unrelated device"));
        }
    }
    Ok(())
}

fn inspect_fds(path: &Path, launch_fd: Option<i32>) -> std::io::Result<()> {
    for (index, entry) in fs::read_dir(path)?.enumerate() {
        if index >= INVENTORY_BOUND {
            return Err(refusal("GPU proof descriptor inventory exceeded bound"));
        }
        let entry = entry?;
        let metadata = fs::metadata(entry.path())?;
        let kind = metadata.file_type();
        let launch =
            launch_fd.is_some_and(|fd| fd >= 3 && entry.file_name() == fd.to_string().as_str());
        if (kind.is_socket() && !launch)
            || kind.is_block_device()
            || (kind.is_char_device()
                && !matches!(
                    (
                        rustix::fs::major(metadata.rdev()),
                        rustix::fs::minor(metadata.rdev())
                    ),
                    (1, 3 | 5 | 7 | 8 | 9)
                ))
        {
            return Err(refusal("GPU proof inherited a socket or unrelated device"));
        }
    }
    Ok(())
}

fn generic_device(device: u64) -> bool {
    matches!(
        (rustix::fs::major(device), rustix::fs::minor(device)),
        (1, 3 | 5 | 7 | 8 | 9) | (5, 0 | 2)
    )
}

fn refusal(message: &'static str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::PermissionDenied, message)
}

#[path = "../../../../tests/support/gpu_proof_domain.rs"]
mod tests;
