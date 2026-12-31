//! Linux ABI boundary for the private, single-process launcher.
//! Prepare all names, descriptors and kernel policy in the parent.
use std::fs::File;
use std::io;
use std::process::Command;

#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
mod filter;
#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
mod root;
#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
pub use root::{ApplicationRoot, ProcessPackage};

/// The host view is selected by the supervisor. There is no generic
/// mount list, extra environment or caller-supplied syscall policy.
pub enum SingleProcess {
    WindowManager,
    /// One pull producer. The service reader and config are never directories.
    Shell {
        socket: File,
        reader: Option<File>,
        config: Option<(std::path::PathBuf, File)>,
    },
    MetadataBroker(File),
    OutputAuthority(File),
    LockProvider {
        directory: File,
        socket: File,
        config: Option<File>,
    },
    System,
    Battery(Vec<std::path::PathBuf>),
    Network,
    Volume(std::path::PathBuf),
}

impl SingleProcess {
    /// Exact glibc siblings, in the same order for pinning and mounting.
    pub fn libraries(&self) -> &'static [&'static str] {
        match self {
            Self::WindowManager | Self::LockProvider { .. } => &["libc.so.6", "libm.so.6"],
            Self::Shell { .. } => &["libc.so.6", "libgcc_s.so.1", "libm.so.6"],
            Self::OutputAuthority(_) => &["libc.so.6"],
            _ => &["libc.so.6", "libgcc_s.so.1"],
        }
    }

    pub fn executable(&self) -> &'static str {
        match self {
            Self::WindowManager => "/wm",
            Self::Shell { .. } => "/shell",
            Self::MetadataBroker(_) => "/broker",
            Self::OutputAuthority(_) => "/output",
            Self::LockProvider { .. } => "/lock",
            _ => "/provider",
        }
    }
}

/// Install last, after stdio and the explicit descriptor handoff. Failure of
/// either kernel policy fails the spawn. There is no reduced policy.
pub fn restrict_single_process_on_exec(
    command: &mut Command,
    program: &File,
    loader: &File,
    libraries: &[File],
    profile: SingleProcess,
) -> io::Result<()> {
    #[cfg(not(all(target_arch = "x86_64", target_pointer_width = "64")))]
    {
        let _ = (command, program, loader, libraries, profile);
        Err(io::ErrorKind::Unsupported.into())
    }
    #[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
    {
        let mut root = root::Root::new(program, loader, libraries, &profile)?;
        let rules = filter::filesystem(program, loader, libraries, &root.readable)?;
        // Command may outlive every caller-owned image. Keep the original
        // inodes pinned through the child's detached mount checks.
        for file in [program, loader].into_iter().chain(libraries) {
            root.readable.push(file.try_clone()?);
        }
        install(command, profile, root, rules, Vec::new())
    }
}

#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
fn install(
    command: &mut Command,
    profile: SingleProcess,
    root: root::Root,
    rules: std::os::fd::OwnedFd,
    font_dirs: Vec<std::ffi::CString>,
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    let mut code = filter::syscalls(&profile, !font_dirs.is_empty());
    let len = u16::try_from(code.len()).map_err(io::Error::other)?;
    root.prepare(command, !font_dirs.is_empty())?;
    super::bind_service_on_exec(command);
    // SAFETY: both buffers are owned by Command. No allocation or locking
    // after fork. The kernel copies the filter before the call returns.
    unsafe {
        command.pre_exec(move || {
            // Keep the role socket pinned through the mount identity check.
            let _pinned = &profile;
            if matches!(profile, SingleProcess::Battery(_)) {
                filter::directory(rules.as_raw_fd(), c"/sys/class/power_supply")?;
            } else if matches!(profile, SingleProcess::LockProvider { .. }) {
                filter::directory(rules.as_raw_fd(), c"/endpoints")?;
            } else if matches!(profile, SingleProcess::Shell { .. }) {
                filter::descriptor_info(rules.as_raw_fd())?;
                if !font_dirs.is_empty() {
                    filter::cache_directory(rules.as_raw_fd())?;
                }
                for directory in &font_dirs {
                    filter::directory(rules.as_raw_fd(), directory)?;
                }
            }
            if libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            let filter = libc::sock_fprog {
                len,
                filter: code.as_mut_ptr(),
            };
            if libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, 0, &filter) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}
