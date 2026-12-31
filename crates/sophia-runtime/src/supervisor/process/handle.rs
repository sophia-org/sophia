//! Keep each launcher's owning handle and its wait and signal operations together.
use super::Child;

#[derive(Debug)]
pub(in crate::supervisor) enum ProcessHandle {
    Native(Child),
    #[cfg(all(
        target_os = "linux",
        any(
            feature = "experimental-linux-wm",
            feature = "experimental-linux-services"
        )
    ))]
    LinuxDirect(Child, std::os::fd::OwnedFd),
    #[cfg(all(sophia_puredarwin, target_os = "macos", feature = "procage-headless"))]
    Procage(Child),
    #[cfg(all(
        not(sophia_puredarwin),
        target_os = "macos",
        feature = "procage-headless"
    ))]
    Procage(Box<procage::Child>),
}

impl ProcessHandle {
    pub(super) fn id(&self) -> u32 {
        match self {
            Self::Native(child) => child.id(),
            #[cfg(all(
                target_os = "linux",
                any(
                    feature = "experimental-linux-wm",
                    feature = "experimental-linux-services"
                )
            ))]
            Self::LinuxDirect(child, _) => child.id(),
            #[cfg(all(target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.id(),
        }
    }

    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        match self {
            Self::Native(child) => child.try_wait(),
            #[cfg(all(
                target_os = "linux",
                any(
                    feature = "experimental-linux-wm",
                    feature = "experimental-linux-services"
                )
            ))]
            Self::LinuxDirect(child, _) => child.try_wait(),
            #[cfg(all(target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.try_wait(),
        }
    }

    pub(super) fn kill(&mut self) -> std::io::Result<()> {
        match self {
            Self::Native(child) => child.kill(),
            #[cfg(all(
                target_os = "linux",
                any(
                    feature = "experimental-linux-wm",
                    feature = "experimental-linux-services"
                )
            ))]
            Self::LinuxDirect(child, _) => child.kill(),
            #[cfg(all(sophia_puredarwin, target_os = "macos", feature = "procage-headless"))]
            Self::Procage(child) => child.kill(),
            // Signal only the unreaped program. Procage's kill() also waits.
            #[cfg(all(
                not(sophia_puredarwin),
                target_os = "macos",
                feature = "procage-headless"
            ))]
            Self::Procage(child) => child.signal_program(rustix::process::Signal::KILL.as_raw()),
        }
    }
}
