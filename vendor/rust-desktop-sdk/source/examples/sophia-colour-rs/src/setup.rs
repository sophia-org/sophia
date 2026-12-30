//! Open the files and bind one fresh source before any drawing.
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    net::{self, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendFlags},
};
use sophia_9p_client::pipeline::IoBudget;
use sophia_application_client::{
    Client, File, Operation, ResultData,
    pixels::{Configure, SessionSource, Settings},
    protocol::{Body, Event, Record},
};

#[cfg(feature = "experimental-pixel-pull")]
use sophia_application_client::pixels::pull::Writer;
#[cfg(not(feature = "experimental-pixel-pull"))]
use sophia_application_client::pixels::{Grant, Writer};
#[cfg(not(feature = "experimental-pixel-pull"))]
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

    fn open_reply(&mut self, file: File) -> Result<ResultData> {
        self.client
            .open(file)
            .map_err(|e| format!("open {file:?}: {e:?}"))?;
        self.next(file)
    }

    fn open(&mut self, file: File) -> Result<()> {
        match self.open_reply(file)? {
            ResultData::Opened => Ok(()),
            other => Err(format!("open {file:?}: {other:?}").into()),
        }
    }

    // A walk that only reached windows/ has no new fid. A walk that
    // reached the window but missed a leaf is a different error.
    fn open_window_file(&mut self, file: File) -> Result<bool> {
        match self.open_reply(file)? {
            ResultData::Opened => Ok(true),
            ResultData::PartialWalk { walked: 1 } => Ok(false),
            ResultData::Refused(Operation::Open, e) if e.0 == 116 => Ok(false),
            other => Err(format!("open {file:?}: {other:?}").into()),
        }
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

    // Startup has no event loop yet. ESTALE on the read can precede End.
    #[cfg(not(feature = "experimental-pixel-pull"))]
    fn first_answer(&mut self, window: u64) -> Result<Option<Vec<u8>>> {
        match self.read(File::PixelRing(window))? {
            ResultData::Pixel(bytes) => Ok(Some(bytes)),
            ResultData::Refused(Operation::Read, e) if e.0 == 116 => self.confirm_end(window, None),
            other => Err(format!("first ring reply: {other:?}").into()),
        }
    }

    // A stale write still needs one read to distinguish an expired grant
    // from a closed window. It never authorizes a new mapping or a frame.
    #[cfg(not(feature = "experimental-pixel-pull"))]
    fn first_write(&mut self, file: File, data: &[u8]) -> Result<bool> {
        self.client
            .write_pixel(file, data)
            .map_err(|e| format!("write {file:?}: {e:?}"))?;
        match self.next(file)? {
            ResultData::Written => Ok(false),
            ResultData::Refused(Operation::Write, e) if e.0 == 116 => Ok(true),
            other => Err(format!("first ring write: {other:?}").into()),
        }
    }

    pub fn request_window(&mut self) -> Result<Body> {
        self.open(File::Main)?;
        self.client
            .create(1, 540, 352)
            .map_err(|_| "Create failed")?;
        self.expect(File::Main, ResultData::Written)?;
        Ok(self.record(File::Main)?.body)
    }

    fn create(&mut self) -> Result<Option<Configure>> {
        let reply = self.request_window()?;
        let Body::Created { request: 1, window } = reply else {
            return Err(format!("Create: {reply:?}").into());
        };
        let label = File::Label(window);
        if !self.open_window_file(label)? {
            return self.confirm_end(window, None);
        }
        self.client
            .label(window, "colour", "Colour Rust")
            .map_err(|_| "label failed")?;
        match self.next(label)? {
            ResultData::Written => {}
            ResultData::Refused(Operation::Write, e) if e.0 == 116 => {
                return self.confirm_end(window, None);
            }
            other => return Err(format!("label: {other:?}").into()),
        }
        let events = File::Events(window);
        if !self.open_window_file(events)? {
            return self.confirm_end(window, None);
        }
        let first = self.record(events)?;
        if let Body::Event {
            event: Event::End { cause },
            ..
        } = first.body
        {
            event!(
                "COLOUR close serial={} reason=End cause={cause}",
                first.serial
            );
            return self.confirm_end(window, Some(cause));
        }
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
        match self.next(events)? {
            ResultData::Written => {}
            ResultData::Refused(Operation::Write, e) if e.0 == 116 => {
                return self.confirm_end(window, None);
            }
            other => return Err(format!("Configure Ack: {other:?}").into()),
        }
        Ok(Some(Configure {
            window,
            serial,
            width,
            height,
            scale,
        }))
    }

    #[cfg(not(feature = "experimental-pixel-pull"))]
    fn retire(&mut self, window: u64) -> Result<()> {
        self.deadline = Instant::now() + Duration::from_secs(5);
        self.client.retire(window).map_err(|_| "Retire failed")?;
        // Policy can close the window first. Either way app-v1 owes one Retired.
        match self.next(File::Main)? {
            ResultData::Written => {}
            ResultData::Refused(Operation::Write, e) if e.0 == 2 => {}
            other => return Err(format!("Retire: {other:?}").into()),
        }
        self.read_retired(window, None)
    }

    // No event loop runs during setup. Only the matching Retired on
    // app-v1 can turn an apparent window loss into a clean end here.
    fn confirm_end<T>(&mut self, window: u64, cause: Option<u32>) -> Result<Option<T>> {
        self.deadline = Instant::now() + Duration::from_secs(5);
        self.read_retired(window, cause)?;
        Ok(None)
    }

    fn read_retired(&mut self, window: u64, expected: Option<u32>) -> Result<()> {
        match self.record(File::Main)?.body {
            Body::Retired { window: id, cause }
                if id == window && expected.is_none_or(|e| e == cause) =>
            {
                event!("COLOUR retired window={id} cause={cause}");
                Ok(())
            }
            _ => Err("expected matching Retired".into()),
        }
    }
}

// Never reset the validation deadline when switching from one channel to the other.
pub(super) fn receive_source<const N: usize>(
    channel: &OwnedFd,
    deadline: Instant,
) -> Result<([u8; N], SessionSource)> {
    let mut fds = [PollFd::new(channel, PollFlags::IN)];
    let until = Timespec::try_from(remaining(deadline)?)?;
    if poll(&mut fds, Some(&until))? != 1 || fds[0].revents() != PollFlags::IN {
        return Err("image source unavailable".into());
    }
    let mut packet = [0u8; N];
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

#[cfg(not(feature = "experimental-pixel-pull"))]
pub(super) const SLOTS: u32 = if cfg!(feature = "compare-three-slots") {
    3
} else {
    2
};

pub(super) struct Active {
    pub files: RoleFiles,
    pub window: u64,
    pub initial: Configure,
    #[cfg(not(feature = "experimental-pixel-pull"))]
    pub grant: Grant,
    pub writer: Writer,
    pub channel: OwnedFd,
}

pub(super) fn prepare(
    mut files: RoleFiles,
    names: &sophia_namespace_client::Namespace,
) -> Result<Option<Active>> {
    let stop = files.deadline;
    #[cfg(feature = "experimental-pixel-pull")]
    files
        .client
        .select_pull()
        .map_err(|_| "pull choice refused")?;
    #[cfg(not(feature = "experimental-pixel-pull"))]
    files
        .client
        .accept_stall_and_session_loss_v2()
        .map_err(|_| "v2 choice refused")?;
    files.open(File::PixelChannel)?;
    let record = files.pixel(File::PixelChannel)?;
    #[cfg(feature = "experimental-pixel-pull")]
    let settings = Settings::pull(&record).map_err(|_| "invalid channel")?;
    #[cfg(not(feature = "experimental-pixel-pull"))]
    let settings =
        Settings::accept_stall_and_session_loss_v2(&record).map_err(|_| "invalid channel")?;
    let c = settings.channel();
    let endpoint = std::str::from_utf8(&c.endpoint[..c.endpoint_length as usize])?;
    let validation = Duration::from_millis(c.validation_timeout_ms.into());
    files.deadline = stop.min(Instant::now() + Duration::from_millis(c.hello_timeout_ms.into()));
    let channel = names.image_channel(sophia_application_client::PATH, endpoint)?;
    #[cfg(feature = "experimental-pixel-pull")]
    let hello = settings
        .pull_hello(&files.client, std::os::fd::AsFd::as_fd(&channel))
        .map_err(|_| "wrong image peer")?;
    #[cfg(not(feature = "experimental-pixel-pull"))]
    let hello = settings.hello();
    if net::send(&channel, &hello, SendFlags::NOSIGNAL | SendFlags::DONTWAIT)? != hello.len() {
        return Err("incomplete Hello".into());
    }
    let grant = settings
        .ready(&files.pixel(File::PixelChannel)?)
        .map_err(|_| "channel not ready")?;
    files.deadline = stop;

    let Some(config) = files.create()? else {
        return Ok(None);
    };
    log_configure(config);
    let window = config.window;
    #[cfg(feature = "experimental-pixel-pull")]
    let writer = {
        files.deadline = stop.min(Instant::now() + validation);
        let (packet, source) = receive_source::<88>(&channel, files.deadline)?;
        let file = File::PixelPull(window);
        files.open(file)?;
        let discovery = files.pixel(file)?;
        let writer = grant
            .bind_pull(&files.client, config, &packet, &discovery, source)
            .map_err(|e| format!("pull bind: {e:?}"))?;
        files.deadline = stop;
        writer
    };
    #[cfg(not(feature = "experimental-pixel-pull"))]
    let writer = {
        let Ok(mut request) = grant.request_growth(config, 7, SLOTS) else {
            event!("COLOUR close reason=outside_grant");
            files.retire(window)?;
            return Ok(None);
        };
        let ring = File::PixelRing(window);
        let frames = File::Frames(window);
        if !files.open_window_file(ring)? || !files.open_window_file(frames)? {
            return files.confirm_end(window, None);
        }
        let started = Instant::now();
        let granted = loop {
            let geometry = request.geometry();
            {
                event!(
                    "COLOUR request slots={} capacity={} timeout_ms={}",
                    geometry.slots,
                    geometry.capacity,
                    validation.as_millis()
                );
            }
            files.deadline = stop;
            let stale = files.first_write(ring, &request.encode())?;
            files.deadline = stop.min(Instant::now() + grant.ring_reply_timeout());
            let Some(reply) = files.first_answer(window)? else {
                return Ok(None);
            };
            if stale {
                return Err("unexpected answer to stale RingRequest".into());
            }
            if matches!(
                v2::Record::decode(Role::Application, Family::Event, &reply),
                Ok(v2::Record::RingRefused(_))
            ) {
                match request
                    .retry_exact(&reply, 8)
                    .map_err(|_| "invalid initial refusal")?
                {
                    Some(q) => {
                        request = q;
                        continue;
                    }
                    None => {
                        event!("COLOUR close reason=ring_refused");
                        files.retire(window)?;
                        return Ok(None);
                    }
                }
            }
            break reply;
        };
        let capacity = request.geometry().capacity;
        if !matches!(
            v2::Record::decode(Role::Application, Family::Event, &granted),
            Ok(v2::Record::RingGranted(_))
        ) {
            return Err("ring grant refused".into());
        }
        let (record, source) = receive_source::<72>(&channel, files.deadline)?;
        let (pending, mapped) = request
            .bind_source(&granted, &record, source)
            .map_err(|e| format!("bind: {e:?}"))?;
        let stale = files.first_write(ring, &mapped)?;
        let Some(answer) = files.first_answer(window)? else {
            return Ok(None);
        };
        if let Ok(v2::Record::RingRefused(r)) =
            v2::Record::decode(Role::Application, Family::Event, &answer)
        {
            let Ok(v2::Record::RingGranted(g)) =
                v2::Record::decode(Role::Application, Family::Event, &granted)
            else {
                return Err("missing initial grant".into());
            };
            if r.ring != Some(g.ring)
                || r.request != g.request
                || r.epochs != g.epochs
                || r.sequence <= g.sequence
            {
                return Err("mismatched initial refusal".into());
            }
            event!("COLOUR close reason=ring_refused");
            files.retire(window)?;
            return Ok(None);
        }
        if stale {
            return Err("expected refusal after stale RingMapped".into());
        }
        let writer = pending.ready(&answer).map_err(|_| "ring not ready")?;
        files.deadline = stop;

        event!(
            "COLOUR ring ready_usec={} capacity={capacity}",
            started.elapsed().as_micros()
        );
        writer
    };
    Ok(Some(Active {
        files,
        window,
        initial: config,
        #[cfg(not(feature = "experimental-pixel-pull"))]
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
