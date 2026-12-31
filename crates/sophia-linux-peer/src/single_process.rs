//! Linux ABI boundary for the private, single-process launcher.
//! Prepare all names, descriptors and kernel policy in the parent.
use std::fs::File;
use std::io;
use std::process::Command;

#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
mod filter;
#[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
mod root;

/// The host view is selected by the supervisor. There is no generic
/// mount list, extra environment or caller-supplied syscall policy.
pub enum SingleProcess {
    WindowManager,
    MetadataBroker(File),
    System,
    Battery(Vec<std::path::PathBuf>),
    Network,
    Volume(std::path::PathBuf),
}

impl SingleProcess {
    pub fn executable(&self) -> &'static str {
        match self {
            Self::WindowManager => "/wm",
            Self::MetadataBroker(_) => "/broker",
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
    libraries: &[File; 2],
    profile: SingleProcess,
) -> io::Result<()> {
    #[cfg(not(all(target_arch = "x86_64", target_pointer_width = "64")))]
    {
        let _ = (command, program, loader, libraries, profile);
        Err(io::ErrorKind::Unsupported.into())
    }
    #[cfg(all(target_arch = "x86_64", target_pointer_width = "64"))]
    {
        use std::os::fd::AsRawFd;
        use std::os::unix::process::CommandExt;
        let root = root::Root::new(program, loader, libraries, &profile)?;
        let rules = filter::filesystem(program, loader, libraries, &root.readable)?;
        let mut code = filter::syscalls(&profile);
        let len = u16::try_from(code.len()).map_err(io::Error::other)?;
        root.prepare(command)?;
        super::bind_service_on_exec(command);
        // SAFETY: both buffers are owned by Command. No allocation or locking
        // after fork. The kernel copies the filter before the call returns.
        unsafe {
            command.pre_exec(move || {
                // Keep the broker socket pinned through the mount identity check.
                let _pinned = &profile;
                if matches!(profile, SingleProcess::Battery(_)) {
                    filter::battery_directory(rules.as_raw_fd())?;
                }
                if libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0) != 0 {
                    return Err(io::Error::last_os_error());
                }
                let filter = libc::sock_fprog {
                    len,
                    filter: code.as_mut_ptr(),
                };
                if libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, 0, &filter) != 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }
}
