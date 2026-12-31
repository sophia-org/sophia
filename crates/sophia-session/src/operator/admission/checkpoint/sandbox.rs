//! Shared sandbox, with a separate store and protocol for each signer.
use super::*;
use rustix::{
    net::{AddressFamily, SocketFlags, SocketType, socketpair},
    process,
};
use sophia_linux_peer::namespace::Namespace;
use std::path::Path;

pub(super) struct SignerProcess(pub(super) sophia_runtime::ProtectedChild);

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
        let mut command = Namespace::signer(signer, store.try_clone()?)?;
        command.stdin(input).args(mode);
        let signer =
            sophia_runtime::ProtectedChild::hold(command.spawn()?).map_err(io::Error::other)?;
        Ok((Self(signer), control))
    }
}
