//! One picture of a screen, for an agent with the whole desktop. The request and
//! its answer go through the agent's files. The pixels go as one sealed file in
//! memory, over a socket of their own, to the process that the agent is.
//!
//! The owner's turn composes, tests and hands over. It never copies the pixels
//! and never waits: the file is made on a thread of its own.
use super::*;
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use sophia_protocol::OutputId;
use std::collections::BTreeSet;
use std::io::IoSlice;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

/// How long a picture may take to be ready, and then to be taken.
const LIMIT: Duration = Duration::from_secs(2);
const BYTES_PER_PIXEL: u32 = 4;

type Shown = BTreeMap<OutputId, BTreeSet<SurfaceId>>;
type File = std::io::Result<OwnedFd>;

/// What a screen showed.
pub(in crate::live_session) struct Shot {
    pub width: u32,
    pub height: u32,
    /// Copies the pixels.
    pub file: Box<dyn FnOnce() -> File + Send>,
}

/// The screens, as the owner has them in this turn.
pub(in crate::live_session) trait Screens {
    /// The connector's name, or `focused`.
    fn named(&self, name: &str) -> Option<OutputId>;
    /// The windows in what every screen shows. None if that of one is not known.
    fn shown(&self) -> Option<Shown>;
    /// Queue a frame to be captured. None: not now.
    fn compose(&mut self, output: OutputId) -> Result<Option<u64>, String>;
    /// The frame may still come to the screen.
    fn holds(&self, output: OutputId, frame: u64) -> bool;
    /// None until all of the screen's heads show this frame.
    fn presented(&self, output: OutputId, frame: u64) -> Option<Shot>;
}

enum Step {
    Composing(Option<u64>),
    Copying(Receiver<File>),
    Ready(OwnedFd),
}

/// A picture from the request until it is taken.
pub(super) struct Picturing {
    grant: Grant,
    output: OutputId,
    since: Instant,
    size: (u32, u32),
    /// The windows in the picture.
    drawn: BTreeSet<SurfaceId>,
    step: Step,
}

impl AgentAccess {
    /// After `turn`, so that whatever ends access has done so.
    pub(in crate::live_session) fn picture(
        &mut self,
        windows: &NativeWindows,
        control: Option<&ControlService>,
        screens: Option<&mut impl Screens>,
    ) {
        let never = &self.settings.never;
        let marked = windows
            .targets()
            .filter(|(recipe, _)| never.contains(*recipe));
        // A window leaves the list before its pixels leave the screen.
        // shortcut: never forgotten, eight bytes for each such window of a login.
        self.marked.extend(marked.map(|(_, target)| target.surface));
        // Also while access is off, so that no old one waits for a later picture.
        let taker = control.and_then(ControlService::try_picture_taker);
        if self.interrupted || self.over() {
            return;
        }
        if let Some(taker) = taker {
            self.hand_over(&taker);
        }
        let Some(on) = &mut self.on else { return };
        if on.picture.is_none() {
            let Some((grant, name)) = on.service.take_capture() else {
                return;
            };
            let output = screens.as_ref().map(|screens| screens.named(&name));
            let refused = match output {
                None => Some((Launched::Failed, "picture failed")),
                Some(None) => Some((Launched::NotListed, "picture refused reason=not-listed")),
                Some(Some(output)) => {
                    on.picture = Some(Picturing {
                        grant,
                        output,
                        since: Instant::now(),
                        size: (0, 0),
                        drawn: BTreeSet::new(),
                        step: Step::Composing(None),
                    });
                    let screens = screens.as_deref();
                    let clean = screens.is_some_and(|screens| self.clean(screens).is_some());
                    (!clean).then_some((Launched::Busy, "picture refused reason=busy"))
                }
            };
            if let Some((result, line)) = refused {
                return self.drop_picture(grant, result, line);
            }
        }
        self.advance(screens);
    }

    /// What the screens show, if no window that is kept from agents is there.
    fn clean(&self, screens: &impl Screens) -> Option<Shown> {
        let shown = screens.shown()?;
        let mut surfaces = shown.values().flatten();
        (!surfaces.any(|surface| self.marked.contains(surface))).then_some(shown)
    }

    fn advance(&mut self, screens: Option<&mut impl Screens>) {
        let Some(mut picture) = self.on.as_mut().and_then(|on| on.picture.take()) else {
            return;
        };
        let grant = picture.grant;
        if picture.since.elapsed() >= LIMIT {
            let line = match picture.step {
                Step::Ready(_) => "picture dropped reason=late",
                _ => "picture failed reason=late",
            };
            // The answer to a picture that was ready is out already.
            return self.drop_picture(grant, Launched::Failed, line);
        }
        let failed = (Launched::Failed, "picture failed");
        let busy = (Launched::Busy, "picture refused reason=busy");
        let refused = match &mut picture.step {
            Step::Composing(frame) => match screens {
                None => Some(failed),
                Some(screens) => {
                    let shot = frame.and_then(|frame| screens.presented(picture.output, frame));
                    match (shot, *frame) {
                        (Some(shot), _) => match self.clean(&*screens) {
                            None => Some(busy),
                            Some(mut shown) => {
                                picture.drawn = shown.remove(&picture.output).unwrap_or_default();
                                picture.size = (shot.width, shot.height);
                                let copying = copy(shot.file);
                                let started = copying.is_ok();
                                if let Ok(file) = copying {
                                    picture.step = Step::Copying(file);
                                }
                                (!started).then_some(failed)
                            }
                        },
                        (None, Some(waits)) => {
                            if !screens.holds(picture.output, waits) {
                                *frame = None;
                            }
                            None
                        }
                        (None, None) => match screens.compose(picture.output) {
                            Ok(queued) => {
                                *frame = queued;
                                None
                            }
                            Err(_) => Some(failed),
                        },
                    }
                }
            },
            Step::Copying(file) => match file.try_recv() {
                Err(TryRecvError::Empty) => None,
                Ok(Ok(file)) => {
                    picture.step = Step::Ready(file);
                    picture.since = Instant::now();
                    self.offer(grant);
                    None
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => Some(failed),
            },
            Step::Ready(_) => None,
        };
        match refused {
            Some((result, line)) => self.drop_picture(grant, result, line),
            None => {
                if let Some(on) = &mut self.on {
                    on.picture = Some(picture);
                }
            }
        }
    }

    /// From here on the agent's process, and no other, can come for it.
    fn offer(&mut self, grant: Grant) {
        let Some(on) = &mut self.on else { return };
        self.record
            .set_picture_for(on.agent.as_ref().map(|agent| agent.pid));
        self.pictures += 1;
        on.service.captured(grant, Launched::Ready(self.pictures));
        self.log("picture ready");
    }

    /// The answer is lost on one that was told already.
    fn drop_picture(&mut self, grant: Grant, result: Launched, line: &str) {
        self.record.set_picture_for(None);
        if let Some(on) = &mut self.on {
            on.picture = None;
            on.service.captured(grant, result);
        }
        self.refused(line);
    }

    /// One connection takes the picture, or nothing does.
    ///
    /// The rule for windows that are kept from agents, once more: a picture goes
    /// if none of them is in it, whatever the screens show by now. One that has
    /// come since is not in it.
    fn hand_over(&mut self, taker: &UnixStream) {
        let Some(on) = &mut self.on else { return };
        let Some(picture) = on.picture.take_if(|p| matches!(p.step, Step::Ready(_))) else {
            return;
        };
        let Step::Ready(file) = &picture.step else {
            return;
        };
        // While the process lives, no other has the number that the door checked.
        let same = on.agent.as_ref().is_some_and(|agent| agent.process.lives());
        let line = if !same || !on.service.may_launch(picture.grant) {
            "picture dropped reason=ended"
        } else if picture.since.elapsed() >= LIMIT {
            "picture dropped reason=late"
        } else if !picture.drawn.is_disjoint(&self.marked) {
            "picture dropped reason=busy"
        } else {
            match send(taker, &record(self.pictures, picture.size), file) {
                Ok(()) => {
                    let (width, height) = picture.size;
                    return self.log(&format!("picture taken width={width} height={height}"));
                }
                Err(_) => "picture dropped reason=failed",
            }
        };
        self.refused(line);
    }
}

fn copy(file: Box<dyn FnOnce() -> File + Send>) -> std::io::Result<Receiver<File>> {
    let (done, copying) = sync_channel(1);
    std::thread::Builder::new()
        .name("sophia-picture".into())
        // Nobody takes it if access has ended, and then it closes here.
        .spawn(move || drop(done.send(file())))?;
    Ok(copying)
}

/// The one message, little-endian: serial, width, height, bytes in a row, format
/// and the length of the file.
fn record(serial: u64, (width, height): (u32, u32)) -> [u8; 32] {
    let stride = width * BYTES_PER_PIXEL;
    let mut record = [0; 32];
    record[..8].copy_from_slice(&serial.to_le_bytes());
    record[8..12].copy_from_slice(&width.to_le_bytes());
    record[12..16].copy_from_slice(&height.to_le_bytes());
    record[16..20].copy_from_slice(&stride.to_le_bytes());
    record[20..24].copy_from_slice(b"RGBA");
    record[24..].copy_from_slice(&(u64::from(stride) * u64::from(height)).to_le_bytes());
    record
}

fn send(taker: &UnixStream, record: &[u8], file: &OwnedFd) -> std::io::Result<()> {
    let rights = [file.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let fits = control.push(SendAncillaryMessage::ScmRights(&rights));
    debug_assert!(fits, "the space is for one handle");
    let flags = SendFlags::DONTWAIT;
    // A taker that has gone must not end Session by a signal. Apple has no flag for one send.
    #[cfg(target_vendor = "apple")]
    rustix::net::sockopt::set_socket_nosigpipe(taker, true)?;
    #[cfg(not(target_vendor = "apple"))]
    let flags = flags | SendFlags::NOSIGNAL;
    let sent = sendmsg(taker, &[IoSlice::new(record)], &mut control, flags)?;
    if sent != record.len() {
        return Err(std::io::ErrorKind::WriteZero.into());
    }
    Ok(())
}

/// The real screens.
pub(in crate::live_session) struct NativeScreens<'a> {
    pub native: &'a mut LiveProductionNativeScanout,
    pub runtime: &'a mut LiveProductionVisualRuntime,
    pub scene: &'a LiveProductionCpuScene,
    pub focused: OutputId,
}

impl Screens for NativeScreens<'_> {
    fn named(&self, name: &str) -> Option<OutputId> {
        if name == "focused" {
            return Some(self.focused);
        }
        let names = [name.to_owned()];
        let mut outputs = self.runtime.logical_viewports().into_iter();
        let named = |output| self.native.output_capture_allowed(output, &names);
        outputs.find_map(|(output, _)| named(output).then_some(output))
    }

    fn shown(&self) -> Option<Shown> {
        self.runtime.shown_surfaces(self.native)
    }

    fn compose(&mut self, output: OutputId) -> Result<Option<u64>, String> {
        let queued = self
            .runtime
            .queue_output_capture(self.native, self.scene, output);
        let queued = queued.map_err(|error| error.to_string())?;
        Ok(queued.map(|frame| frame.raw()))
    }

    fn holds(&self, output: OutputId, frame: u64) -> bool {
        self.native.output_capture_frame_retained(output, frame)
    }

    fn presented(&self, output: OutputId, frame: u64) -> Option<Shot> {
        let capture = self.runtime.presented_output_capture(self.native, output)?;
        if capture.identity().output() != output || capture.identity().frame() != frame {
            return None;
        }
        Some(Shot {
            width: capture.image().width(),
            height: capture.image().height(),
            file: Box::new(move || sophia_linux_peer::sealed_file(capture.image().rgba())),
        })
    }
}
