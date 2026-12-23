//! Shared sandbox, with a separate store and protocol for each signer.
use super::*;
use rustix::{
    net::{AddressFamily, SocketFlags, SocketType, socketpair},
    process,
};
use std::{
    os::fd::AsRawFd,
    path::Path,
    process::{Child, Command, Stdio},
};

pub(super) struct SignerProcess(pub(super) Child);

impl SignerProcess {
    pub(super) fn spawn(
        signer: &Path,
        store: &File,
        mode: Option<&str>,
    ) -> io::Result<(Self, OwnedFd)> {
        if !process::getuid().is_root() || !process::geteuid().is_root() {
            return Err(denied());
        }
        protected_directory(store)?;
        let (control, input) = socketpair(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        let signer_store = store.try_clone()?;
        let mut sandbox = Command::new("/usr/bin/bwrap");
        sandbox
            .env_clear()
            .current_dir("/")
            .stdin(input)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .args([
                "--die-with-parent",
                "--new-session",
                "--unshare-all",
                "--unshare-user",
                "--uid",
                "0",
                "--gid",
                "0",
                "--cap-drop",
                "ALL",
                "--clearenv",
                "--ro-bind",
                "/usr/lib",
                "/usr/lib",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib",
                "/lib64",
                "--ro-bind",
                "/etc/ld.so.cache",
                "/etc/ld.so.cache",
                "--ro-bind",
            ])
            .arg(signer)
            .args(["/signer", "--ro-bind-fd"])
            .arg(signer_store.as_raw_fd().to_string())
            .args(["/key", "--chdir", "/key", "/signer"]);
        sophia_linux_peer::inherit_one_fd_on_exec(&mut sandbox, signer_store.into())?;
        Ok((Self(sandbox.args(mode).spawn()?), control))
    }
}

impl Drop for SignerProcess {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
