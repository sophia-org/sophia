//! Linux executable startup only. The launch owner transfers one connected
//! descriptor before exec. Consume it before opening any other files.
use rustix::net::{AddressFamily, SocketType, sockopt};
use sophia_application_client::Client;
use std::{
    env, io,
    os::{
        fd::{FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
    time::{Duration, Instant},
};

const KEY: &str = "SOPHIA_LAUNCH_AUTH_FD";

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected a Sophia native launch channel",
    )
}

fn number(text: &str) -> io::Result<RawFd> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    text.parse::<RawFd>()
        .ok()
        .filter(|&n| n > 2)
        .ok_or_else(invalid)
}

/// Called once at the start of main, before threads, UI or namespace lookup.
/// Adopt the launch descriptor only in the executable.
#[allow(unsafe_code)]
fn take_at_startup() -> io::Result<UnixStream> {
    let value = env::var_os(KEY).ok_or_else(invalid)?;
    // SAFETY: the process is still single-threaded and nothing holds an
    // environment pointer. The value above is an owned copy.
    unsafe { env::remove_var(KEY) };
    let raw = number(value.to_str().ok_or_else(invalid)?)?;
    // SAFETY: F_SETFD takes an integer argument. Linux checks the descriptor
    // before setting the flag. Do not adopt a stale number on failure.
    if unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this is a checked descriptor above stdio transferred by exec.
    // No threads, file opens or other owners can intervene at startup.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    if sockopt::socket_type(&fd)? != SocketType::STREAM
        || sockopt::socket_domain(&fd)? != AddressFamily::UNIX
    {
        return Err(invalid());
    }
    let relay = UnixStream::from(fd);
    relay.peer_addr()?;
    Ok(relay)
}

pub(super) fn run() -> crate::setup::Result<()> {
    let relay = take_at_startup()?;
    let names = sophia_namespace_client::Namespace::from_env()?;
    let role = sophia_application_client::connect(&names)?;
    let start = Instant::now();
    let mut login = sophia_application_client::login(role, relay, 0)
        .map_err(|_| "cannot start native login")?;
    while !login.ready() {
        if start.elapsed() >= Duration::from_secs(5) {
            return Err("login timed out".into());
        }
        login
            .dispatch(start.elapsed().as_millis() as u64, 65536)
            .map_err(|e| format!("native login failed: {e}"))?;
        login
            .wait_for_io(Duration::from_millis(20))
            .map_err(|_| "login wait failed")?;
    }
    let admitted = login
        .into_authenticated()
        .map_err(|_| "native admission failed")?;
    let (client, relay) = Client::from_login(admitted).map_err(|_| "invalid role root")?;
    let result = crate::window::run(client, &names);
    drop(relay);
    result
}
