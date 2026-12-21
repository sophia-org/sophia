//! Private child of the protected login launcher. Never install setuid.
use rustix::{io::FdFlags, net::sockopt, process};
use sophia_session::{operator::SessionHandoff, run_assistant_session};
use std::{io, os::fd::AsFd, os::unix::net::UnixStream};

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    // The custodian creates the pair before dropping to the login account.
    let user = process::getuid();
    if user.is_root() || user != process::geteuid() || process::getgid() != process::getegid() {
        return Err("expected an unprivileged login account".into());
    }
    process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
    rustix::io::fcntl_setfd(io::stdin(), FdFlags::CLOEXEC)?;
    let channel = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    if sockopt::socket_type(&channel)? != rustix::net::SocketType::STREAM
        || !channel.local_addr()?.is_unnamed()
        || !channel.peer_addr()?.is_unnamed()
        || !sockopt::socket_peercred(&channel)?.uid.is_root()
    {
        return Err("expected the protected launcher on standard input".into());
    }
    let handoff = SessionHandoff::receive(channel)?;
    run_assistant_session(args, handoff)
}
