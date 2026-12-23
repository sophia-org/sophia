//! Post-PAM half of the private tty entry. The administrator arranges one
//! carrier in the private directory. No listener survives in the desktop.
use super::*;
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::{os::unix::fs::FileTypeExt, process::Stdio};

fn open(root: &File, name: &str, kind: OFlags) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    Ok(openat(root, name, flags | kind, Mode::empty())?.into())
}

fn enabled_registration(root: &File) -> io::Result<(File, File, File)> {
    let bytes = protected_bytes(open(root, "remote.kdl", OFlags::empty())?, 4096)?;
    if sophia_config::parse_remote_login_enabled(&bytes) != Ok(true) {
        return Err(denied());
    }
    let profile = open(root, "profile", OFlags::empty())?;
    let relay = open(root, "relay", OFlags::empty())?;
    let receipts = open(root, "receipts", OFlags::DIRECTORY)?;
    let p: Profile = protected_object(profile.try_clone()?, 65536)?;
    let service = protected_object(relay.try_clone()?, 8192)?;
    revocation::preflight(&receipts, &p.selection(&service))?;
    Ok((profile, relay, receipts))
}

/// The VT manager checks policy before PAM. Only an authenticated start
/// supplies a keyboard directory on stdin and can request a handoff.
/// Local retirement needs neither a live carrier nor an enabled entry.
pub fn run_remote_manager(mode: &str, keyboard: File) -> io::Result<()> {
    if !process::getuid().is_root() || !process::geteuid().is_root() {
        return Err(denied());
    }
    process::set_dumpable_behavior(process::DumpableBehavior::NotDumpable)?;
    let root = installed_state()?;
    let mode = match mode {
        "--check-enabled" => return enabled_registration(&root).map(drop),
        "--revoke-device" | "--revoke-agent" => {
            let key = if mode == "--revoke-device" {
                let relay: relay::ServiceProfile =
                    protected_object(open(&root, "relay", OFlags::empty())?, 8192)?;
                relay.device_key
            } else {
                let profile: Profile =
                    protected_object(open(&root, "profile", OFlags::empty())?, 65536)?;
                profile.agent.ok_or_else(denied)?.key
            };
            return revocation::retire(&open(&root, "receipts", OFlags::DIRECTORY)?, key);
        }
        "--create" => b'E',
        "--resume" => b'A',
        _ => return Err(denied()),
    };
    let launcher = std::env::current_exe()?;
    program::protected_executable(&launcher)?;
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
    let (profile, relay, receipts) = enabled_registration(root)?;
    let host = open(root, "host", OFlags::empty())?;
    protected(&host)?;
    let policies = open(root, "policies", OFlags::DIRECTORY)?;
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
    let signer = match open(root, "agent", OFlags::DIRECTORY) {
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
