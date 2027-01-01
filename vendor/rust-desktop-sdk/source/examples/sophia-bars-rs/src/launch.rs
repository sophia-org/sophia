//! Take the descriptors that the launcher supplied and sign in to Session.
use sophia_launch_client::Client;
use sophia_shell_client::{ExclusivePanel, ShellClientOptions, ShellConnection};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    os::{
        fd::{AsFd, AsRawFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    time::Duration,
};

pub type Error = Box<dyn std::error::Error>;
const TIMEOUT: Duration = Duration::from_secs(5);

/// A signed-in panel. Dropping `_channel` would end the launch. The pins name
/// the Session process and stay open as long as the connection.
pub struct Launch {
    pub connection: ShellConnection,
    pub _channel: Box<dyn std::any::Any>,
    pub _pins: [OwnedFd; 2],
}

fn descriptor(name: &str) -> Result<i32, Error> {
    let text = std::env::var(name).map_err(|_| format!("{name} is not set"))?;
    text.parse()
        .ok()
        .filter(|fd| *fd > 2 && text.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| format!("{name} is not a descriptor").into())
}

#[allow(unsafe_code)]
pub fn start(pointer: bool) -> Result<Launch, Error> {
    let path = std::env::var_os("SOPHIA_SHELL_9P_SOCKET").ok_or("no shell endpoint")?;
    let relay = descriptor("SOPHIA_LAUNCH_AUTH_FD")?;
    // SAFETY: fcntl only reads the flags of a descriptor that may be missing.
    if unsafe { libc::fcntl(relay, libc::F_GETFD) } < 0 {
        return Err("the launch descriptor is missing".into());
    }
    // SAFETY: the launcher hands the sources to this process alone. No thread or
    // other descriptor exists yet, and each is adopted only once. A relay that is
    // named as a source is refused, because it is no such file.
    let sources = unsafe { ExclusivePanel::inherit_sources()? };
    // SAFETY: as above, for the relay.
    let relay = unsafe { UnixStream::from_raw_fd(relay) };
    // SAFETY: the stream owns this open descriptor.
    if unsafe { libc::fcntl(relay.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let role = UnixStream::connect(path)?;
    // SAFETY: geteuid has no preconditions.
    let user = unsafe { libc::geteuid() };
    // Both streams must reach the same live Session before the first request.
    let pins = ExclusivePanel::session_pins(role.as_fd(), relay.as_fd(), user)?;
    let mut login = Client::with_timeout(role, relay, b"shell", b"bar", TIMEOUT)?;
    while !login.ready() {
        login.poll()?;
        if !login.ready() {
            login.wait_for_io(Duration::from_millis(50))?;
        }
    }
    let admitted = login.into_authenticated()?;
    let options = if pointer {
        ShellClientOptions::panel_outputs_pointer(TIMEOUT)
    } else {
        ShellClientOptions::panel_outputs(TIMEOUT)
    };
    let mut connection = ShellConnection::from_attached(admitted.role, admitted.root, options)?;
    connection.give_pixel_sources(sources)?;
    Ok(Launch {
        connection,
        _channel: Box::new(admitted.relay),
        _pins: pins,
    })
}

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: libc::c_int) {
    STOPPING.store(true, Ordering::Relaxed);
}

/// Session asks a component to stop with SIGTERM and expects a clean exit.
#[allow(unsafe_code)]
pub fn stop_on_sigterm() {
    // SAFETY: the handler only stores to an atomic, which is signal safe.
    unsafe {
        libc::signal(
            libc::SIGTERM,
            stop as extern "C" fn(libc::c_int) as libc::sighandler_t,
        );
    }
}

pub fn stopping() -> bool {
    STOPPING.load(Ordering::Relaxed)
}
