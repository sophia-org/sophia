//! One launched window. Keep receiving events independently of frame
//! settlement. A hidden window may have no presentation time for a long time.
use crate::colour::{Action, Colour, Controls};
use crate::setup::{Active, Result, RoleFiles, log_configure, prepare};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_9p_client::pipeline::IoBudget;
use sophia_application_client::pixels::Configure;
use sophia_application_client::{
    Client, File, Operation, ResultData,
    pixels::Receipt,
    protocol::{Body, Event, Record},
};
use sophia_namespace_client::Namespace;
use sophia_shell_protocol::pixel_ring::PresentedResult;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const SLOT: u32 = 1;
const FIRST: u64 = 13;
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

pub(super) fn run(client: Client, names: &Namespace) -> Result<()> {
    event!("COLOUR opt_in version=2 risks=desktop_stall,loss_of_desktop_session");
    let files = RoleFiles {
        client,
        deadline: Instant::now() + Duration::from_secs(15),
    };
    let Some(active) = prepare(files, names)? else {
        return Ok(());
    };
    let mut state = WindowLoop {
        configured: active.initial.serial,
        latest: active.initial,
        redraws: VecDeque::from([(active.initial, Colour::default())]),
        controls: Controls::default(),
        active,
        next: FIRST,
        submission: None,
        closing: None,
        retiring: false,
    };
    state.draw()?;
    state.read(File::Frames(state.active.window))?;
    state.read(File::Events(state.active.window))?;
    state.read(File::PixelChannel)?;
    state.serve()
}

// One writer and one unreleased offer suffice here. A pending Presented
// does not pin the slot. Replies to the write and the waiting frame read
// may arrive in either order.
struct Submission {
    bytes: Vec<u8>,
    retry: Option<Instant>,
    backoff: Duration,
}
struct WindowLoop {
    active: Active,
    controls: Controls,
    latest: Configure,
    configured: u64,
    next: u64,
    redraws: VecDeque<(Configure, Colour)>,
    submission: Option<Submission>,
    closing: Option<Instant>,
    retiring: bool,
}

impl WindowLoop {
    fn read(&mut self, file: File) -> Result<()> {
        self.active
            .files
            .client
            .read(file)
            .map_err(|e| format!("read {file:?}: {e:?}").into())
    }

    fn draw(&mut self) -> Result<()> {
        if self.closing.is_some() || self.submission.is_some() || !self.active.writer.free(SLOT) {
            return Ok(());
        }
        let Some((config, colour)) = self.redraws.pop_front() else {
            return Ok(());
        };
        let writer = &mut self.active.writer;
        if self.configured != config.serial {
            writer
                .reconfigure(config)
                .map_err(|e| format!("resize: {e:?}"))?;
            self.configured = config.serial;
        }
        let frame = self.next;
        self.next = frame.checked_add(1).ok_or("frame number exhausted")?;
        let offer = writer
            .draw(SLOT, frame, |pixels| colour.paint(pixels))
            .map_err(|e| format!("draw {frame}: {e:?}"))?;
        event!(
            "COLOUR frame frame={frame} configure={} width={} height={} colour={}",
            config.serial,
            offer.width,
            offer.height,
            colour.index()
        );
        self.submission = Some(Submission {
            bytes: offer.encode(),
            retry: None,
            backoff: Duration::from_millis(2),
        });
        self.write()
    }

    fn write(&mut self) -> Result<()> {
        let offer = self.submission.as_mut().ok_or("missing offer")?;
        offer.retry = None;
        self.active
            .files
            .client
            .write_pixel(File::Frames(self.active.window), &offer.bytes)
            .map_err(|e| format!("offer: {e:?}").into())
    }

    fn receipt(&mut self, record: &[u8]) -> Result<()> {
        let r = self
            .active
            .writer
            .receipt(record)
            .map_err(|e| format!("frame receipt: {e:?}"))?;
        match r {
            Receipt::Outcome(frame, result) => {
                event!("COLOUR outcome frame={frame} result={result:?}")
            }
            Receipt::Released(source) => event!(
                "COLOUR released frame={} slot={} generation={}",
                self.next - 1,
                source.slot,
                source.generation
            ),
            Receipt::Presented(
                frame,
                PresentedResult::Shown {
                    time_usec,
                    refresh_count,
                },
            ) => event!(
                "COLOUR Shown frame={frame} time_usec={time_usec} refresh_count={refresh_count}"
            ),
            Receipt::Presented(frame, PresentedResult::NeverShown(cause)) => {
                event!("COLOUR NeverShown frame={frame} cause={cause:?}")
            }
        }
        self.read(File::Frames(self.active.window))
    }

    fn event(&mut self, record: Record) -> Result<()> {
        let Body::Event { lease, event, .. } = record.body else {
            return Err("expected event".into());
        };
        let serial = record.serial;
        let id = self.active.window;
        let action = match event {
            Event::End { cause } => {
                event!("COLOUR close serial={serial} reason=End cause={cause}");
                self.closing = Some(Instant::now() + CLOSE_LIMIT);
                self.retiring = true;
                return self.read(File::Main);
            }
            Event::Configure {
                width,
                height,
                scale,
            } => {
                self.latest = Configure {
                    window: id,
                    serial,
                    width,
                    height,
                    scale,
                };
                log_configure(self.latest);
                // Check the original ceiling now, even if a previous image
                // is waiting for release. This constructs no second ring.
                if self.active.grant.request_max(self.latest, 7, 3).is_err() {
                    Action::Close
                } else {
                    Action::Redraw
                }
            }
            _ => {
                let action = self.controls.handle(event, lease);
                match event {
                    Event::Focus { group, .. } => {
                        event!("COLOUR focus serial={serial} lease={lease} group={group}")
                    }
                    Event::Unfocus { .. } => event!("COLOUR unfocus serial={serial} lease={lease}"),
                    Event::Cancel { scope, .. } => {
                        event!("COLOUR cancel serial={serial} lease={lease} scope={scope}")
                    }
                    Event::Input(_) if action != Action::None => event!(
                        "COLOUR input serial={serial} lease={lease} colour={}",
                        self.controls.colour.index()
                    ),
                    _ => {}
                }
                action
            }
        };
        match action {
            Action::Redraw => {
                // Bound local work, keeping the oldest unanswered resize.
                if self.redraws.len() == 16 {
                    self.redraws.pop_back();
                }
                self.redraws.push_back((self.latest, self.controls.colour));
            }
            Action::Close => {
                let reason = match event {
                    Event::CloseRequested => "CloseRequested",
                    Event::Configure { .. } => "outside_grant",
                    _ => "Escape",
                };
                event!("COLOUR close serial={serial} reason={reason}");
                self.closing = Some(Instant::now() + CLOSE_LIMIT);
            }
            Action::None => {}
        }
        if event.needs_ack() {
            self.active
                .files
                .client
                .ack(id, serial)
                .map_err(|e| format!("Ack: {e:?}"))?;
            Ok(())
        } else {
            self.read(File::Events(id))
        }
    }

    fn reply(&mut self, file: File, result: ResultData) -> Result<bool> {
        let id = self.active.window;
        match (file, result) {
            (
                File::Main,
                ResultData::Record(Record {
                    body: Body::Retired { window, cause },
                    ..
                }),
            ) if self.retiring && window == id => {
                event!("COLOUR retired window={id} cause={cause}");
                return Ok(true);
            }
            (File::Main, ResultData::Written) if self.retiring => self.read(File::Main)?,
            (File::Events(_), ResultData::Record(event)) => self.event(event)?,
            (File::Events(_), ResultData::Written) if self.closing.is_some() => {
                self.active
                    .files
                    .client
                    .retire(id)
                    .map_err(|e| format!("Retire: {e:?}"))?;
                self.retiring = true;
            }
            (File::Events(_), ResultData::Written) => self.read(File::Events(id))?,
            // Retire makes the window files stale immediately. Stop all
            // producer work while waiting for the terminal app-v1 record.
            (File::Frames(_), _) if self.closing.is_some() => {}
            (File::Frames(_), ResultData::Written) => {
                self.submission.take().ok_or("unexpected frame write")?;
            }
            (File::Frames(_), ResultData::Pixel(bytes)) => self.receipt(&bytes)?,
            (File::Frames(_), ResultData::Refused(Operation::Write, errno)) if errno.0 == 11 => {
                let s = self.submission.as_mut().ok_or("unexpected backpressure")?;
                s.retry = Some(Instant::now() + s.backoff);
                s.backoff = (s.backoff * 2).min(Duration::from_millis(64));
                event!("COLOUR retry frame={} reason=EAGAIN", self.next - 1);
            }
            (File::Frames(_), ResultData::Refused(Operation::Write, errno)) if errno.0 == 116 => {
                // A later Configure can retire an unanswered intermediate size.
                let frame = self.next - 1;
                if self.configured >= self.latest.serial {
                    return Err("current ring or Configure is stale".into());
                }
                self.submission.take().ok_or("unexpected frame refusal")?;
                self.active
                    .writer
                    .not_admitted(SLOT, frame)
                    .map_err(|_| "ambiguous frame refusal")?;
                event!("COLOUR stale frame={frame} configure={}", self.configured);
            }
            (File::PixelChannel, ResultData::Pixel(_)) => {
                event!("COLOUR channel closed");
                return Ok(true);
            }
            (file, result) => {
                return Err(format!("unexpected reply on {file:?}: {result:?}").into());
            }
        }
        Ok(false)
    }

    fn serve(&mut self) -> Result<()> {
        loop {
            use sophia_9p_client::pipeline::PipelineError;
            use sophia_application_client::Error;
            use std::io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
            match self.active.files.client.poll(&mut IoBudget::new(65536)) {
                Ok(()) => {}
                Err(Error::Transport(PipelineError::Io(
                    UnexpectedEof | BrokenPipe | ConnectionReset,
                ))) => {
                    event!("COLOUR disconnected");
                    return Ok(());
                }
                Err(e) => return Err(format!("role poll: {e:?}").into()),
            }
            while let Some((file, result)) = self
                .active
                .files
                .client
                .take()
                .map_err(|e| format!("role reply: {e:?}"))?
            {
                if self.reply(file, result)? {
                    return Ok(());
                }
            }
            self.draw()?;
            let retry = self.submission.as_ref().and_then(|s| s.retry);
            if let Some(end) = self.closing {
                if Instant::now() >= end {
                    return Err("Retired deadline expired".into());
                }
            } else if retry.is_some_and(|t| Instant::now() >= t) {
                self.write()?;
            }
            let wake = self
                .closing
                .or_else(|| self.submission.as_ref().and_then(|s| s.retry));
            let timeout = wake
                .map(|t| Timespec::try_from(t.saturating_duration_since(Instant::now())))
                .transpose()?;
            let client = &self.active.files.client;
            let io = client.io_interest().map_err(|_| "role wait failed")?;
            if io.immediate {
                continue;
            }
            let mut flags = PollFlags::IN;
            if io.writable {
                flags |= PollFlags::OUT;
            }
            let mut fds = [
                PollFd::new(client, flags),
                PollFd::new(&self.active.channel, PollFlags::IN),
            ];
            match poll(&mut fds, timeout.as_ref()) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
                Ok(_) if fds[1].revents().contains(PollFlags::HUP) => {
                    event!("COLOUR disconnected");
                    return Ok(());
                }
                Ok(_) if !fds[1].revents().is_empty() => {
                    return Err("unexpected image channel event".into());
                }
                Ok(_) => {}
            }
        }
    }
}
