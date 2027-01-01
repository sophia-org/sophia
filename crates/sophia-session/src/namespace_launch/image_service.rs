//! The image socket beside one application's 9P socket, joined to its login,
//! and the two queues between the serving thread and Session's owner.
use super::NamespaceViewLease;
use super::image_budget::{ALL_APPLICATIONS_BYTES, ImageBudget, LAUNCH_ACCOUNT_BYTES};
use super::images::{ApplicationImages, ImageEvent};
use super::reviewed_programs::ReviewedPrograms;
use rustix::event::{PollFd, PollFlags};
use sophia_9p::ConnectionId;
use sophia_9p_authority::windows::{ConfigureRefusal, PixelGrant, WindowConnection, WindowExport};
use sophia_protocol::application_files::{WindowEnd, WindowName};
use sophia_protocol::pixel_ring::{Channel, ChannelClosedReason, Epochs, PresentedResult};
use sophia_protocol::{ClientAdmissionContext, SurfaceId};
use sophia_runtime::authenticated_files::AuthenticatedFiles;
use sophia_runtime::image_channel::{
    IMAGE_ENDPOINT_BASENAME, ImageChannelListener, ImageChannelPeer, ImageChannelRole,
    ImageHelloPending,
};
use sophia_runtime::{EngineInstance, PolicyPeerIdentity};
use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Never used twice, so no connection can resume the channel of another.
static CONNECTIONS: AtomicU64 = AtomicU64::new(1);
/// After a failed accept, which can leave the socket readable.
const ACCEPT_PAUSE: Duration = Duration::from_millis(10);

/// What the images of one launch need from Session's owner.
#[derive(Clone)]
pub struct ImageHost {
    #[cfg(all(test, t461_slot))]
    pub(super) trial: Option<super::dispatch::transfer::service::Setup>,
    /// Its limits. Each connection gets epochs of its own.
    pub grant: PixelGrant,
    /// Only these programs get images.
    pub programs: ReviewedPrograms,
    pub account: ImageBudget,
    pub engine: EngineInstance,
    /// A name for each new window that no other surface has.
    pub surface: Arc<dyn Fn() -> SurfaceId + Send + Sync>,
}

/// The largest image of a window.
const LARGEST: (u32, u32) = (3840, 2160);
/// Window names begin here. Those of X are its window numbers, below 1 << 29.
const FIRST_SURFACE: u32 = 1 << 31;

impl ImageHost {
    /// None while no build is reviewed.
    pub fn for_session(engine: EngineInstance, programs: ReviewedPrograms) -> Option<Self> {
        if programs.is_empty() {
            return None;
        }
        let name = IMAGE_ENDPOINT_BASENAME.as_bytes();
        let mut endpoint = [0; 64];
        endpoint[..name.len()].copy_from_slice(name);
        let (max_width, max_height) = LARGEST;
        let limits = Channel {
            serial: 0,
            // Each connection gets its own.
            epochs: Epochs {
                connection_epoch: 1,
                content_grant_epoch: 1,
                channel_generation: 1,
            },
            // ResourceStatus has a 4 MiB extent limit. Announce exactly
            // what this receiver can settle before any allocation.
            max_slot_bytes: if cfg!(all(feature = "native-pixel-pull", target_arch = "x86_64")) {
                4 << 20
            } else {
                u64::from(max_width) * u64::from(max_height) * 4
            },
            max_grant_bytes: 256 * 1024 * 1024,
            max_width,
            max_height,
            // One for each private image, and one to draw in.
            max_slots: 3,
            hello_timeout_ms: 500,
            validation_timeout_ms: 2000,
            endpoint_length: name.len() as u32,
            endpoint,
        };
        // No guarantee of the contract is proved on this host.
        let grant = PixelGrant::v2(limits, 0).expect("fixed limits");
        #[cfg(all(feature = "native-pixel-pull", target_arch = "x86_64"))]
        let grant = grant.with_pull();
        let next = AtomicU32::new(FIRST_SURFACE);
        Some(Self {
            grant,
            programs,
            #[cfg(all(test, t461_slot))]
            trial: None,
            account: ImageBudget::new(ALL_APPLICATIONS_BYTES),
            engine,
            surface: Arc::new(move || SurfaceId::new(next.fetch_add(1, Ordering::Relaxed), 1)),
        })
    }

    /// For one launch entry of the policy, kept until Session ends. All its
    /// launches pay from this account, so a restart gives no fresh allowance.
    pub fn for_entry(&self) -> Self {
        Self {
            account: self.account.within(LAUNCH_ACCOUNT_BYTES),
            ..self.clone()
        }
    }

    /// For one launch of this program.
    pub(super) fn for_launch(&self, program: &Path) -> Option<Self> {
        self.programs.allows(program).then(|| self.clone())
    }
}

/// What Session's owner tells a window with images.
#[derive(Clone, Copy, Debug)]
pub enum ImageCommand {
    Configure {
        window: WindowName,
        size: (u32, u32),
        scale: u32,
    },
    Presented {
        window: WindowName,
        frame: u64,
        result: PresentedResult,
        /// All of the window was drawn for it. Not told to the application.
        full_damage: bool,
    },
    /// Asks it to end the window itself.
    Close { window: WindowName },
}

/// Session's end, for one connection. Both directions end with the connection.
pub struct ImageLink {
    /// Each with the login that it happened under.
    pub events: Receiver<(ClientAdmissionContext, ImageEvent)>,
    commands: Sender<ImageCommand>,
    wake: sophia_9p::unix::Wake,
}

impl ImageLink {
    /// False once the connection has ended.
    pub fn send(&self, command: ImageCommand) -> bool {
        let sent = self.commands.send(command).is_ok();
        self.wake.wake();
        sent
    }
}

enum State {
    Waiting,
    Hello(ImageHelloPending),
    Ready(ImageChannelPeer),
    Closed,
}

pub(super) struct ImageService {
    // Goes before the directory that its path is resolved through.
    listener: ImageChannelListener,
    _directory: File,
    expected: PolicyPeerIdentity,
    grant: PixelGrant,
    accept_not_before: Option<Instant>,
    state: State,
    images: ApplicationImages,
    events: Sender<(ClientAdmissionContext, ImageEvent)>,
    commands: Receiver<ImageCommand>,
}

/// The socket of a connection that is not served yet, with its grant.
pub(super) struct ImageSocket {
    listener: ImageChannelListener,
    directory: File,
    pub(super) grant: PixelGrant,
}

impl ImageSocket {
    /// None if another connection of this endpoint has images already.
    pub(super) fn bind(
        host: &ImageHost,
        view: &NamespaceViewLease,
        endpoint: &str,
    ) -> io::Result<Option<Self>> {
        let path = view.directory().join(endpoint);
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        let directory = File::open(parent)?;
        // The view's own path may be too long for a socket address.
        let short = format!("/proc/self/fd/{}/.", directory.as_raw_fd());
        let listener = match ImageChannelListener::bind(Path::new(&short)) {
            Ok(listener) => listener,
            Err(error) if error.kind() == ErrorKind::AddrInUse => return Ok(None),
            Err(error) => return Err(error),
        };
        let number = CONNECTIONS.fetch_add(1, Ordering::Relaxed);
        let limits = *host.grant.channel();
        let grant = host
            .grant
            .for_channel(Channel {
                epochs: Epochs {
                    connection_epoch: number,
                    channel_generation: number,
                    ..limits.epochs
                },
                ..limits
            })
            .map_err(|_| ErrorKind::InvalidInput)?;
        Ok(Some(Self {
            listener,
            directory,
            grant,
        }))
    }

    pub(super) fn serve(
        self,
        host: &ImageHost,
        expected: PolicyPeerIdentity,
        connection: &WindowConnection,
    ) -> (ImageService, ImageLink) {
        let (events, heard) = channel();
        let (commands, taken) = channel();
        let (surface, wake) = (host.surface.clone(), connection.wake());
        let released = wake.clone();
        let images = ApplicationImages::new(
            self.grant,
            &host.account,
            host.engine,
            Box::new(move || surface()),
            Arc::new(move || released.wake()),
        );
        let service = ImageService {
            listener: self.listener,
            _directory: self.directory,
            expected,
            grant: self.grant,
            accept_not_before: None,
            state: State::Waiting,
            images,
            events,
            commands: taken,
        };
        let link = ImageLink {
            events: heard,
            commands,
            wake,
        };
        (service, link)
    }
}

impl ImageService {
    pub(super) fn poll_fds(&self) -> Vec<PollFd<'_>> {
        let mut fds = Vec::new();
        if self.accept_not_before.is_none() {
            fds.push(PollFd::from_borrowed_fd(
                self.listener.readiness(),
                PollFlags::IN,
            ));
        }
        match &self.state {
            State::Hello(hello) => {
                fds.push(PollFd::from_borrowed_fd(hello.socket(), PollFlags::IN))
            }
            State::Ready(peer) => {
                let interest = PollFlags::IN;
                #[cfg(all(feature = "native-pixel-pull", target_arch = "x86_64"))]
                let interest = interest | self.images.pull_interest(&mut fds);
                fds.push(PollFd::from_borrowed_fd(peer.socket(), interest));
            }
            State::Waiting | State::Closed => {}
        }
        fds
    }

    /// Before the application's requests are served.
    pub(super) fn before(&mut self, connection: &mut WindowConnection) {
        let (files, id) = connection.files();
        let files = files.files_mut();
        while let Ok(command) = self.commands.try_recv() {
            // A window that has ended meanwhile hears nothing more.
            match command {
                ImageCommand::Configure {
                    window,
                    size,
                    scale,
                } => {
                    let result = files.try_configure(id, window, size, scale);
                    if result == Err(ConfigureRefusal::InitialBudget) {
                        // This runs before the connection updates its clock. With no
                        // Configure to read, the client needs an explicit end now.
                        files.set_time(super::images::monotonic_usec());
                        if files.end_window(id, window, WindowEnd::Budget) {
                            let limit = self.grant.channel();
                            crate::session_eprintln!(
                                "sophia_native_window schema=1 status=ended cause=budget width={} height={} scale={} max_width={} max_height={} max_slot_bytes={} max_grant_bytes={}",
                                size.0,
                                size.1,
                                scale,
                                limit.max_width,
                                limit.max_height,
                                limit.max_slot_bytes,
                                limit.max_grant_bytes,
                            );
                        }
                    }
                    result.is_ok()
                }
                ImageCommand::Presented {
                    window,
                    frame,
                    result,
                    full_damage,
                } => {
                    #[cfg(all(feature = "native-pixel-pull", target_arch = "x86_64"))]
                    if self.grant.version() == 19 {
                        self.images.pull_presented(window, result);
                        continue;
                    }
                    self.images.presented(window, frame, result, full_damage);
                    files.frame_presented(id, window, frame, result)
                }
                ImageCommand::Close { window } => files.request_close(id, window),
            };
        }
    }

    /// After the application's requests were served. True if Session's owner
    /// has something to take.
    pub(super) fn after(&mut self, connection: &mut WindowConnection) -> io::Result<bool> {
        let (files, id) = connection.files();
        let changed = self.join(files, id, Instant::now());
        let mut told = false;
        #[cfg(all(feature = "native-pixel-pull", target_arch = "x86_64"))]
        let events = if self.grant.version() == 19 {
            self.images.pull_turn(files, id)?
        } else {
            self.images.turn(files.files_mut(), id)
        };
        #[cfg(not(all(feature = "native-pixel-pull", target_arch = "x86_64")))]
        let events = self.images.turn(files.files_mut(), id);
        // Without a login the connection ends, and all its windows with it.
        if !events.is_empty()
            && let Ok(admission) = files.check_side_channel(id, Instant::now())
        {
            for event in events {
                told |= self.events.send((admission, event)).is_ok();
            }
        }
        // What the work changed may answer a read that waits.
        if self.images.worked() || changed {
            connection.wake().wake();
        }
        Ok(told)
    }

    /// Accepts one connector and looks at the Hello. True if the channel's
    /// state has changed.
    fn join(
        &mut self,
        files: &mut AuthenticatedFiles<WindowExport>,
        id: ConnectionId,
        now: Instant,
    ) -> bool {
        // Later connectors are taken too, and dropped.
        if self.accept_not_before.is_none_or(|at| now >= at) {
            self.accept_not_before = None;
            match self
                .listener
                .accept_authenticated(self.expected, id, files, now)
            {
                Ok(Some(peer)) if matches!(self.state, State::Waiting) => {
                    let epochs = self.grant.channel().epochs;
                    let time = self.grant.channel().hello_timeout_ms;
                    self.state = ImageHelloPending::new(
                        peer,
                        ImageChannelRole::Application(self.grant.version()),
                        epochs.connection_epoch,
                        epochs.channel_generation,
                        now + Duration::from_millis(time.into()),
                    )
                    .map_or(State::Closed, State::Hello);
                }
                Ok(_) => {}
                Err(_) => self.accept_not_before = Some(now + ACCEPT_PAUSE),
            }
        }
        let ended = match std::mem::replace(&mut self.state, State::Closed) {
            State::Hello(mut hello) => match hello.poll(files, now) {
                Ok(false) => {
                    self.state = State::Hello(hello);
                    return false;
                }
                Ok(true) => match hello.into_peer() {
                    Ok(peer) => match peer.socket().try_clone_to_owned() {
                        Ok(channel) => {
                            self.images.opened(files.files_mut(), id, channel);
                            self.state = State::Ready(peer);
                            return true;
                        }
                        Err(_) => ChannelClosedReason::ProtocolFault,
                    },
                    Err(_) => ChannelClosedReason::ProtocolFault,
                },
                Err(error) => match error.kind() {
                    ErrorKind::TimedOut => ChannelClosedReason::HelloTimeout,
                    ErrorKind::BrokenPipe | ErrorKind::ConnectionReset => {
                        ChannelClosedReason::PeerDisconnect
                    }
                    ErrorKind::PermissionDenied => ChannelClosedReason::GrantRevoked,
                    _ => ChannelClosedReason::ProtocolFault,
                },
            },
            State::Ready(peer) => {
                if !self.images.is_open() {
                    return false;
                }
                if peer.check(files, now).is_ok() {
                    self.state = State::Ready(peer);
                    return false;
                }
                ChannelClosedReason::GrantRevoked
            }
            other => {
                self.state = other;
                return false;
            }
        };
        self.images.close(files.files_mut(), id, ended);
        true
    }
}

#[path = "../../tests/support/image_link.rs"]
pub(crate) mod tests;
