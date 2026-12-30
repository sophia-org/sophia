//! Keep event acknowledgments independent from the single source loan.
//! Only a checked SP1R permits another paint after cancellation.
use crate::colour::{Action, Controls};
use crate::setup::{Active, Result, RoleFiles, log_configure, prepare};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sophia_9p_client::pipeline::IoBudget;
use sophia_application_client::{
    Client, File, ResultData,
    pixels::{Configure, pull::Receipt},
    protocol::{Body, Event, Record},
};
use sophia_namespace_client::Namespace;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(5);

pub(super) fn run(client: Client, names: &Namespace) -> Result<()> {
    event!("COLOUR opt_in version=19");
    let files = RoleFiles {
        client,
        deadline: Instant::now() + Duration::from_secs(15),
    };
    let Some(active) = prepare(files, names)? else {
        return Ok(());
    };
    let mut state = Window {
        latest: active.initial,
        active,
        controls: Controls::default(),
        frame: 0,
        redraw: true,
        cancelled: false,
        retry_at: None,
        ack: false,
        closing: false,
        deadline: None,
    };
    state.draw()?;
    state.read(File::Events(state.active.window))?;
    state.read(File::PixelChannel)?;
    state.serve()
}

struct Window {
    active: Active,
    controls: Controls,
    latest: Configure,
    frame: u64,
    redraw: bool,
    cancelled: bool,
    retry_at: Option<Instant>,
    ack: bool,
    closing: bool,
    deadline: Option<Instant>,
}

impl Window {
    fn read(&mut self, file: File) -> Result<()> {
        self.active
            .files
            .client
            .read(file)
            .map_err(|e| format!("read {file:?}: {e:?}").into())
    }

    fn draw(&mut self) -> Result<()> {
        if self.retry_at.is_some_and(|at| Instant::now() < at) {
            return Ok(());
        }
        self.retry_at = None;
        if self.closing || self.ack || !self.redraw || !self.active.writer.free() {
            return Ok(());
        }
        let colour = self.controls.colour;
        let (width, height) = self
            .active
            .writer
            .dimensions(self.latest)
            .map_err(|_| "outside grant")?;
        self.deadline = Some(Instant::now() + LIMIT);
        self.frame = self
            .active
            .writer
            .submit(&mut self.active.files.client, self.latest, |dst| {
                colour.paint(dst)
            })
            .map_err(|e| format!("submit: {e:?}"))?;
        event!(
            "COLOUR frame frame={} configure={} width={width} height={height} colour={}",
            self.frame,
            self.latest.serial,
            colour.index()
        );
        self.redraw = false;
        Ok(())
    }

    fn event(&mut self, record: Record) -> Result<()> {
        let Body::Event { event, lease, .. } = record.body else {
            return Err("expected window event".into());
        };
        let window = self.active.window;
        let serial = record.serial;
        let action = match event {
            Event::End { .. } => {
                self.closing = true;
                self.deadline = Some(Instant::now() + LIMIT);
                return self.read(File::Main);
            }
            Event::Configure {
                width,
                height,
                scale,
            } => {
                self.latest = Configure {
                    window,
                    serial,
                    width,
                    height,
                    scale,
                };
                log_configure(self.latest);
                if self.active.writer.dimensions(self.latest).is_err() {
                    Action::Close
                } else {
                    Action::Redraw
                }
            }
            _ => self.controls.handle(event, lease),
        };
        match action {
            Action::Redraw => self.redraw = true,
            Action::Close => {
                self.closing = true;
                self.deadline = Some(Instant::now() + LIMIT);
                event!("COLOUR close serial={serial}");
            }
            Action::None => {}
        }
        if event.needs_ack() {
            self.ack = true;
            self.active
                .files
                .client
                .ack(window, serial)
                .map_err(|e| format!("Ack: {e:?}"))?;
            Ok(())
        } else {
            self.read(File::Events(window))
        }
    }

    fn reply(&mut self, file: File, result: ResultData) -> Result<bool> {
        let id = self.active.window;
        match (file, result) {
            (File::Main, ResultData::Written) if self.closing => self.read(File::Main)?,
            (
                File::Main,
                ResultData::Record(Record {
                    body: Body::Retired { window, cause },
                    ..
                }),
            ) if self.closing && window == id => {
                event!("COLOUR retired window={id} cause={cause}");
                return Ok(true);
            }
            (File::Events(_), ResultData::Record(record)) => self.event(record)?,
            (File::Events(_), ResultData::Written) if self.ack => {
                self.ack = false;
                if self.closing {
                    self.active
                        .files
                        .client
                        .retire(id)
                        .map_err(|_| "Retire failed")?;
                } else {
                    self.read(File::Events(id))?;
                }
            }
            (File::PixelPull(_), _) if self.closing => {}
            (File::PixelPull(_), ResultData::Written) => self.read(file)?,
            (File::PixelPull(_), ResultData::Pixel(bytes)) => {
                match self
                    .active
                    .writer
                    .receipt(&bytes)
                    .map_err(|e| format!("pull receipt: {e:?}"))?
                {
                    Receipt::Requested => self.read(file)?,
                    Receipt::Outcome { cancelled } => {
                        self.cancelled = cancelled;
                        let outcome = if cancelled { "Cancelled" } else { "Accepted" };
                        event!("COLOUR outcome frame={} result={outcome}", self.frame);
                        self.read(file)?;
                    }
                    Receipt::Released => {
                        event!(
                            "COLOUR released frame={} generation={}",
                            self.frame,
                            self.frame
                        );
                        self.deadline = None;
                        if self.cancelled {
                            self.redraw = true;
                            self.retry_at = Some(Instant::now() + Duration::from_millis(500));
                        }
                    }
                }
            }
            (file, _) => return Err(format!("unexpected response on {file:?}").into()),
        }
        Ok(false)
    }

    fn serve(&mut self) -> Result<()> {
        loop {
            if self.deadline.is_some_and(|end| Instant::now() >= end) {
                return Err("pull deadline".into());
            }
            self.active
                .files
                .client
                .poll(&mut IoBudget::new(65536))
                .map_err(|e| format!("poll: {e:?}"))?;
            while let Some((file, result)) = self
                .active
                .files
                .client
                .take()
                .map_err(|e| format!("reply: {e:?}"))?
            {
                if self.reply(file, result)? {
                    return Ok(());
                }
            }
            self.draw()?;
            let client = &self.active.files.client;
            let io = client.io_interest().map_err(|_| "role wait")?;
            if io.immediate {
                continue;
            }
            let mut flags = PollFlags::IN;
            if io.writable {
                flags |= PollFlags::OUT;
            }
            let mut fds = [
                PollFd::new(client, flags),
                PollFd::new(&self.active.channel, PollFlags::IN | PollFlags::RDHUP),
            ];
            let timeout = self
                .deadline
                .or(self.retry_at)
                .map(|t| Timespec::try_from(t.saturating_duration_since(Instant::now())))
                .transpose()?;
            match poll(&mut fds, timeout.as_ref()) {
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
                Ok(_) if !fds[1].revents().is_empty() => {
                    return Err("image channel lost or unexpected descriptor".into());
                }
                _ => {}
            }
        }
    }
}
