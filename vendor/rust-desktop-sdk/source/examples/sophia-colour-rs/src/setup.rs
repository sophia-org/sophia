//! Open the files and bind one fresh ring before any drawing.
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{self, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendFlags},
};
use sophia_9p_client::pipeline::IoBudget;
use sophia_application_client::{
    Client, File, ResultData,
    pixels::{Configure, Grant, SessionSource, Settings, Writer},
    protocol::{Body, Event, Record},
};

use sophia_shell_protocol::pixel_ring::{Family, Role, v2};
use std::{
    error::Error,
    io::IoSliceMut,
    mem::MaybeUninit,
    os::fd::OwnedFd,
    time::{Duration, Instant},
};
pub(super) type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn remaining(deadline: Instant) -> Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .ok_or_else(|| "COLOUR first-frame deadline expired".into())
}

pub(super) struct RoleFiles {
    pub client: Client,
    pub deadline: Instant,
}

impl RoleFiles {
    fn next(&mut self, expected: File) -> Result<ResultData> {
        loop {
            remaining(self.deadline)?;
            self.client
                .poll(&mut IoBudget::new(65536))
                .map_err(|e| format!("role poll: {e:?}"))?;
            if let Some((file, result)) = self
                .client
                .take()
                .map_err(|e| format!("role reply: {e:?}"))?
            {
                if file != expected {
                    return Err(format!("reply for {file:?}, expected {expected:?}").into());
                }
                return Ok(result);
            }
            self.client
                .wait_for_io(remaining(self.deadline)?.min(Duration::from_millis(20)))
                .map_err(|_| "role wait failed")?;
        }
    }

    pub fn expect(&mut self, file: File, expected: ResultData) -> Result<()> {
        let answer = self.next(file)?;
        if answer != expected {
            return Err(format!("{file:?} expected {expected:?}, got {answer:?}").into());
        }
        Ok(())
    }

    fn open(&mut self, file: File) -> Result<()> {
        self.client
            .open(file)
            .map_err(|e| format!("open {file:?}: {e:?}"))?;
        self.expect(file, ResultData::Opened)
    }

    fn read(&mut self, file: File) -> Result<ResultData> {
        self.client
            .read(file)
            .map_err(|e| format!("read {file:?}: {e:?}"))?;
        self.next(file)
    }

    pub fn record(&mut self, file: File) -> Result<Record> {
        match self.read(file)? {
            ResultData::Record(record) => Ok(record),
            other => Err(format!("record on {file:?}: {other:?}").into()),
        }
    }

    pub fn pixel(&mut self, file: File) -> Result<Vec<u8>> {
        match self.read(file)? {
            ResultData::Pixel(data) => Ok(data),
            other => Err(format!("pixel record on {file:?}: {other:?}").into()),
        }
    }

    pub fn send(&mut self, file: File, data: &[u8]) -> Result<()> {
        self.client
            .write_pixel(file, data)
            .map_err(|e| format!("write {file:?}: {e:?}"))?;
        self.expect(file, ResultData::Written)
    }

    pub fn request_window(&mut self) -> Result<Body> {
        self.open(File::Main)?;
        self.client
            .create(1, 540, 352)
            .map_err(|_| "Create failed")?;
        self.expect(File::Main, ResultData::Written)?;
        Ok(self.record(File::Main)?.body)
    }

    fn create(&mut self) -> Result<Configure> {
        let reply = self.request_window()?;
        let Body::Created { request: 1, window } = reply else {
            return Err(format!("Create: {reply:?}").into());
        };
        let label = File::Label(window);
        self.open(label)?;
        self.client
            .label(window, "colour", "Colour Rust")
            .map_err(|_| "label failed")?;
        self.expect(label, ResultData::Written)?;
        let events = File::Events(window);
        self.open(events)?;
        let first = self.record(events)?;
        let Body::Event {
            event:
                Event::Configure {
                    width,
                    height,
                    scale,
                },
            ..
        } = first.body
        else {
            return Err("missing first Configure".into());
        };
        let serial = first.serial;
        self.client.ack(window, serial).map_err(|_| "Ack failed")?;
        self.expect(events, ResultData::Written)?;
        Ok(Configure {
            window,
            serial,
            width,
            height,
            scale,
        })
    }

    fn retire(&mut self, window: u64) -> Result<()> {
        self.client.retire(window).map_err(|_| "Retire failed")?;
        self.expect(File::Main, ResultData::Written)?;
        match self.record(File::Main)?.body {
            Body::Retired { window: id, cause } if id == window => {
                event!("COLOUR retired window={id} cause={cause}");
                Ok(())
            }
            _ => Err("expected Retired".into()),
        }
    }
}

// Never reset the ring's deadline when switching from one channel to the other.
fn receive_source(channel: &OwnedFd, deadline: Instant) -> Result<([u8; 72], SessionSource)> {
    let mut fds = [PollFd::new(channel, PollFlags::IN)];
    let until = Timespec::try_from(remaining(deadline)?)?;
    if poll(&mut fds, Some(&until))? != 1 || fds[0].revents() != PollFlags::IN {
        return Err("image source unavailable".into());
    }
    let mut packet = [0u8; 72];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let received = net::recvmsg(
        channel,
        &mut [IoSliceMut::new(&mut packet)],
        &mut control,
        RecvFlags::DONTWAIT | RecvFlags::CMSG_CLOEXEC,
    )?;
    if received.bytes != packet.len()
        || received
            .flags
            .intersects(ReturnFlags::TRUNC | ReturnFlags::CTRUNC)
    {
        return Err("incomplete image source".into());
    }
    let mut messages = control.drain();
    let Some(RecvAncillaryMessage::ScmRights(mut rights)) = messages.next() else {
        return Err("no source handle".into());
    };
    let fd = rights.next().ok_or("missing source handle")?;
    if rights.next().is_some() || messages.next().is_some() {
        return Err("extra source handles".into());
    }
    // SAFETY: the launch owner controls the pinned namespace and supplies
    // the socket beside the authenticated role (a private issuer in tests).
    // It provides one exclusive writer with fixed storage and reads a slot
    // only between Offer and Released. Bind verifies both records first.
    #[allow(unsafe_code)]
    let source = unsafe { SessionSource::from_session(fd) };
    Ok((packet, source))
}

pub(super) struct Active {
    pub files: RoleFiles,
    pub window: u64,
    pub initial: Configure,
    pub grant: Grant,
    pub writer: Writer,
    pub channel: OwnedFd,
}

pub(super) fn prepare(
    mut files: RoleFiles,
    names: &sophia_namespace_client::Namespace,
) -> Result<Option<Active>> {
    let stop = files.deadline;
    files
        .client
        .accept_stall_and_session_loss_v2()
        .map_err(|_| "v2 choice refused")?;
    files.open(File::PixelChannel)?;
    let record = files.pixel(File::PixelChannel)?;
    let settings =
        Settings::accept_stall_and_session_loss_v2(&record).map_err(|_| "invalid channel")?;
    let c = settings.channel();
    let endpoint = std::str::from_utf8(&c.endpoint[..c.endpoint_length as usize])?;
    let validation = Duration::from_millis(c.validation_timeout_ms.into());
    files.deadline = stop.min(Instant::now() + Duration::from_millis(c.hello_timeout_ms.into()));
    let channel = names.image_channel(sophia_application_client::PATH, endpoint)?;
    let capacity = c.max_slot_bytes;
    let hello = settings.hello();
    if net::send(&channel, &hello, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != hello.len() {
        return Err("incomplete Hello".into());
    }
    let grant = settings
        .ready(&files.pixel(File::PixelChannel)?)
        .map_err(|_| "channel not ready")?;
    files.deadline = stop;

    let config = files.create()?;
    log_configure(config);
    let window = config.window;
    let Ok(request) = grant.request_max(config, 7, 3) else {
        event!("COLOUR close reason=outside_grant");
        files.retire(window)?;
        return Ok(None);
    };
    let ring = File::PixelRing(window);
    let frames = File::Frames(window);
    files.open(ring)?;
    files.open(frames)?;
    event!("COLOUR request slots=3 capacity={capacity}");
    let started = Instant::now();
    files.deadline = stop.min(started + validation);
    files.send(ring, &request.encode())?;
    // A source delivered first stays queued. A refused request owes no fd.
    let granted = files.pixel(ring)?;
    if !matches!(
        v2::Record::decode(Role::Application, Family::Event, &granted),
        Ok(v2::Record::RingGranted(_))
    ) {
        return Err("ring grant refused".into());
    }
    let (record, source) = receive_source(&channel, files.deadline)?;
    let (pending, mapped) = request
        .bind_source(&granted, &record, source)
        .map_err(|e| format!("bind: {e:?}"))?;
    files.send(ring, &mapped)?;
    let writer = pending
        .ready(&files.pixel(ring)?)
        .map_err(|_| "ring not ready")?;
    files.deadline = stop;

    event!(
        "COLOUR ring ready_usec={} capacity={capacity}",
        started.elapsed().as_micros()
    );
    Ok(Some(Active {
        files,
        window,
        initial: config,
        grant,
        writer,
        channel,
    }))
}

pub(super) fn log_configure(c: sophia_application_client::pixels::Configure) {
    event!(
        "COLOUR configure serial={} width={} height={} scale={}",
        c.serial,
        c.width,
        c.height,
        c.scale
    );
}
