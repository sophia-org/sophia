//! Take the descriptors that the launcher supplied and sign in to Session.
use sophia_image_producer::ExclusivePanel;
use sophia_launch_client::Client;
use sophia_shell_client::{ShellClientOptions, ShellConnection};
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
    pub source: ExclusivePanel,
    pub thickness: u32,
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
pub fn start() -> Result<Launch, Error> {
    let path = std::env::var_os("SOPHIA_SHELL_9P_SOCKET").ok_or("no shell endpoint")?;
    let thickness = std::env::var("SOPHIA_SHELL_BAR_THICKNESS")?.parse()?;
    let relay = descriptor("SOPHIA_LAUNCH_AUTH_FD")?;
    let pixels = descriptor("SOPHIA_PIXEL_SOURCE_FD")?;
    // SAFETY: fcntl only reads the flags of descriptors that may be missing.
    if relay == pixels
        || [relay, pixels]
            .iter()
            .any(|fd| unsafe { libc::fcntl(*fd, libc::F_GETFD) } < 0)
    {
        return Err("the launch descriptors are missing".into());
    }
    // SAFETY: the launcher hands both descriptors to this process alone. No
    // thread or other descriptor exists yet, and each is adopted only once.
    let (source, relay) = unsafe {
        (
            ExclusivePanel::inherit(pixels)?,
            UnixStream::from_raw_fd(relay),
        )
    };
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
    #[cfg(not(feature = "experimental-target-pointer"))]
    let options = ShellClientOptions::panel_pull(TIMEOUT);
    #[cfg(feature = "experimental-target-pointer")]
    let options = ShellClientOptions::panel_pointer(TIMEOUT);
    let connection = ShellConnection::from_attached(admitted.role, admitted.root, options)?;
    Ok(Launch {
        connection,
        source,
        thickness,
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
