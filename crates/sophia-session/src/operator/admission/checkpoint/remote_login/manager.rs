//! Post-PAM half of the private tty entry. The administrator arranges one
//! carrier in the private directory. No listener survives in the desktop.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::{os::unix::fs::FileTypeExt, process::Stdio};

fn require_enabled(root: &File) -> io::Result<()> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = openat(root, "remote.kdl", flags, Mode::empty())?;
    let bytes = protected_bytes(file.into(), 4096)?;
    if sophia_config::parse_remote_login_enabled(&bytes) != Ok(true) {
        return Err(denied());
    }
    Ok(())
}

/// The VT manager checks policy before PAM. Only an authenticated start
/// supplies a keyboard directory on stdin and can request a handoff.
pub fn run_remote_manager(mode: &str, keyboard: File) -> io::Result<()> {
    if !process::getuid().is_root() || !process::geteuid().is_root() {
        return Err(denied());
    }
    process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
    let mode = match mode {
        "--check-enabled" => return require_enabled(&installed_state()?),
        "--create" => b'E',
        "--resume" => b'A',
        _ => return Err(denied()),
    };
    let launcher = std::env::current_exe()?;
    program::protected_executable(&launcher)?;
    let root = installed_state()?;
    let mut command = Command::new(launcher);
    command
        .env_clear()
        .current_dir("/")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    transfer(&root, mode, keyboard, command)
}

pub(super) fn transfer(
    root: &File,
    mode: u8,
    keyboard: File,
    mut command: Command,
) -> io::Result<()> {
    keyboard_directory(&keyboard)?;
    // The administrator may have disabled the entry during the PAM conversation.
    require_enabled(root)?;
    let open = |name: &str, kind: OFlags| -> io::Result<File> {
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        Ok(openat(root, name, flags | kind, Mode::empty())?.into())
    };
    let profile = open("profile", OFlags::empty())?;
    let relay = open("relay", OFlags::empty())?;
    let host = open("host", OFlags::empty())?;
    for file in [&profile, &relay, &host] {
        protected(file)?;
    }
    let policies = open("policies", OFlags::DIRECTORY)?;
    let receipts = open("receipts", OFlags::DIRECTORY)?;
    protected_pair(&policies, &receipts)?;
    let path = std::fs::symlink_metadata("transport")?;
    if !path.file_type().is_socket() || path.uid() != 0 || path.mode() & 0o077 != 0 {
        return Err(denied());
    }
    // A stale or full carrier must not leave the authenticated tty hung.
    let socket = net::socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
        None,
    )?;
    net::connect(&socket, &net::SocketAddrUnix::new("transport")?)?;
    let transport = UnixStream::from(socket);
    transport.set_nonblocking(false)?;
    let (manager, input) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )?;
    let mut header = *b"SOPHRM01_";
    header[8] = mode;
    send_files(
        &manager,
        &header,
        &[
            profile.as_fd(),
            policies.as_fd(),
            receipts.as_fd(),
            keyboard.as_fd(),
        ],
    )?;
    header[5] = b'T';
    // The launcher checks this packet against its independent profile.
    // A leftover agent directory cannot silently fall back to human-only.
    let signer = match open("agent", OFlags::DIRECTORY) {
        Ok(store) => {
            protected_pair(&store, &policies)?;
            protected_pair(&store, &receipts)?;
            let path = std::env::current_exe()?.with_file_name("sophia-assistant-signer");
            program::protected_executable(&path)?;
            program::protected_executable(std::path::Path::new("/usr/bin/bwrap"))?;
            Some(sandbox::SignerProcess::spawn(
                &path,
                &store,
                Some("--remote"),
            )?)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let (_guard, signer) = signer.unzip();
    let mut files = vec![relay.as_fd(), host.as_fd(), transport.as_fd()];
    if let Some(channel) = &signer {
        header[7] = b'2';
        files.push(channel.as_fd());
    }
    send_files(&manager, &header, &files)?;
    drop(signer);
    drop(transport);

    // Even the launcher cannot reopen a key or a receipt by path.
    sophia_linux_peer::mask_directories_on_exec(&mut command, &[root])?;
    sophia_linux_peer::cloexec_inherited_fds_on_exec(&mut command);
    sophia_linux_peer::bind_login_on_exec(&mut command);
    let mut launcher = command.stdin(input).spawn()?;
    drop(command);
    if !launcher.wait()?.success() {
        return Err(denied());
    }
    Ok(())
}
