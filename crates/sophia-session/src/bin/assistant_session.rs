//! Private child of the protected login launcher. Never install setuid.
use rustix::{io::FdFlags, net::sockopt, process};
use sophia_session::{operator::SessionHandoff, run_assistant_session};
use std::{io, os::fd::AsFd, os::unix::net::UnixStream, process::ExitCode};

fn run() -> Result<(), Box<dyn std::error::Error>> {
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
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
        })
        .collect::<Result<Vec<_>, _>>()?;
    run_assistant_session(&args, handoff)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("sophia-assistant-session: startup or session failed");
            ExitCode::FAILURE
        }
    }
}
