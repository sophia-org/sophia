//! Single-window, growth-only policy for v2. The caller drains all releases
//! before requesting another source. Presented events can arrive much later.
//! Drive this alongside input. Never block for a source while polling 9P.
use super::*;
use crate::{Client, File, Operation, ResultData};
use sophia_shell_protocol::pixel_ring::{RingClosedReason, RingDiscard, RingRef};
use std::time::{Duration, Instant};

enum Step {
    Request(Request),
    Source(Request, Vec<u8>),
    Mapped(PendingWriter),
    RefusalOnly(PendingWriter),
    Closing(RingRef),
}

/// Result of one replacement step. A refused size leaves the old writer live.
#[derive(Debug)]
pub enum Change {
    Waiting,
    Ready,
    Refused,
    Closed,
}

/// A single pending resize. Drop with the connection on any error.
pub struct Growth {
    step: Option<Step>,
    command: Vec<u8>,
    next: u64,
    retry: Option<Instant>,
    backoff: Duration,
    deadline: Option<Instant>,
    reply_timeout: Duration,
    window: u64,
    preference: u32,
}

impl Grant {
    /// Local reply watchdog, armed after the successful RingRequest write.
    /// Session starts its validation clock at admission and decides whether
    /// it expired. Allow another second for delivery of its final record.
    pub fn ring_reply_timeout(&self) -> Duration {
        Duration::from_millis(self.0.validation_timeout_ms.into()) + Duration::from_secs(1)
    }
}

impl Request {
    pub fn geometry(&self) -> RingGeometry {
        self.expected
    }
}

impl Writer {
    pub fn capacity(&self) -> u64 {
        self.producer.ring.grant.geometry.capacity
    }
    pub fn fits(&self, config: Configure) -> bool {
        let r = &self.producer.ring.request;
        config.window == r.window && config.checked_size(r.bounds, self.capacity()).is_ok()
    }
    pub fn configure_serial(&self) -> u64 {
        self.producer.ring.request.configure
    }
}

impl Growth {
    /// The preference is two or three for these clients. The grant still
    /// controls the actual slot count. Never lower it on memory pressure
    /// except by issuing a distinct, smaller request after a budget refusal.
    pub fn new(writer: &Writer, grant: &Grant, preference: u32) -> Result<Self> {
        let g = writer.producer.ring.grant;
        if grant.1 != Version::AcceptStallAndSessionLossV2
            || grant.0.epochs != g.epochs
            || !(2..=3).contains(&preference)
        {
            return Err(Error::Invalid);
        }
        Ok(Self {
            step: None,
            command: Vec::new(),
            next: g.request,
            retry: None,
            backoff: Duration::ZERO,
            deadline: None,
            reply_timeout: grant.ring_reply_timeout(),
            window: writer.producer.ring.request.window,
            preference,
        })
    }
    pub fn busy(&self) -> bool {
        self.step.is_some()
    }
    pub fn needs_source(&self) -> bool {
        matches!(self.step, Some(Step::Source(..)))
    }
    pub fn wake(&self) -> Option<Instant> {
        self.retry.into_iter().chain(self.deadline).min()
    }
    fn write(&mut self, client: &mut Client, bytes: Vec<u8>, step: Step) -> Result<()> {
        self.backoff = Duration::from_millis(2);
        self.command = bytes;
        self.step = Some(step);
        client
            .write_pixel(File::PixelRing(self.window), &self.command)
            .map_err(|_| Error::Invalid)
    }
    fn request(&mut self, client: &mut Client, q: Request) -> Result<()> {
        self.deadline = None;
        self.write(client, q.encode(), Step::Request(q))
    }
    pub fn start(
        &mut self,
        client: &mut Client,
        grant: &Grant,
        writer: &Writer,
        config: Configure,
    ) -> Result<()> {
        let p = &writer.producer;
        if self.busy() || p.slots.iter().any(|s| s.frame.is_some()) {
            return Err(Error::Busy);
        }
        if writer.fits(config)
            || config.window != self.window
            || config.serial <= writer.configure_serial().max(p.configure_floor)
            || grant.0.epochs != p.ring.grant.epochs
            || grant.1 != Version::AcceptStallAndSessionLossV2
        {
            return Err(Error::Invalid);
        }
        self.next = self.next.checked_add(1).ok_or(Error::Exhausted)?;
        let mut q = grant.request_growth(config, self.next, self.preference)?;
        q.sequence = p.sequence;
        self.request(client, q)
    }
    /// Call after poll. A temporarily full record queue has no grant
    /// deadline. Retry exactly the original bytes at a bounded rate.
    pub fn tick(&mut self, client: &mut Client) -> Result<()> {
        let now = Instant::now();
        if self.deadline.is_some_and(|d| now >= d) {
            return Err(Error::Stale);
        }
        if self.retry.is_some_and(|t| now >= t) {
            client
                .write_pixel(File::PixelRing(self.window), &self.command)
                .map_err(|_| Error::Invalid)?;
            self.retry = None;
        }
        Ok(())
    }
    /// Reading Presented may free the last answer place on a hidden
    /// window. Retry only an unadmitted request, never a pending write.
    pub fn presented(&mut self) {
        if self.retry.is_some() && matches!(self.step, Some(Step::Request(_))) {
            self.retry = Some(Instant::now());
        }
    }

    pub fn source(
        &mut self,
        client: &mut Client,
        record: &[u8],
        source: SessionSource,
    ) -> Result<()> {
        let Some(Step::Source(request, reply)) = self.step.take() else {
            return Err(Error::Stale);
        };
        let (pending, mapped) = request
            .bind_source(&reply, record, source)
            .map_err(|_| Error::Invalid)?;
        self.write(client, mapped, Step::Mapped(pending))
    }
    fn done(&mut self) {
        self.step = None;
        self.retry = None;
        self.deadline = None;
        self.command.clear();
    }
    /// Supply only a result from this window's pixel-ring-v2 file.
    pub fn reply(
        &mut self,
        client: &mut Client,
        writer: &mut Writer,
        result: ResultData,
    ) -> Result<Change> {
        let bytes = match result {
            ResultData::Written if self.busy() => {
                if matches!(self.step, Some(Step::Request(_))) {
                    self.deadline = Some(Instant::now() + self.reply_timeout);
                }
                client
                    .read(File::PixelRing(self.window))
                    .map_err(|_| Error::Invalid)?;
                return Ok(Change::Waiting);
            }
            ResultData::Refused(Operation::Write, e) if e.0 == 11 && self.busy() => {
                let limit = if matches!(self.step, Some(Step::Request(_))) {
                    Duration::from_secs(1)
                } else {
                    Duration::from_millis(64)
                };
                self.retry = Some(Instant::now() + self.backoff);
                self.backoff = (self.backoff * 2).min(limit);
                return Ok(Change::Waiting);
            }
            ResultData::Refused(Operation::Write, e) if e.0 == 116 => match self.step.take() {
                Some(Step::Mapped(pending)) => {
                    // Session can refuse an expired grant before RingMapped arrives.
                    // Keep the original deadline and accept only its queued refusal.
                    self.step = Some(Step::RefusalOnly(pending));
                    client
                        .read(File::PixelRing(self.window))
                        .map_err(|_| Error::Invalid)?;
                    return Ok(Change::Waiting);
                }
                Some(Step::Closing(_)) => {
                    self.done();
                    return Ok(Change::Closed);
                }
                _ => return Err(Error::Invalid),
            },
            ResultData::Pixel(data) => data,
            _ => return Err(Error::Invalid),
        };
        let event = v2::Record::decode(APP, Family::Event, &bytes).map_err(|_| Error::Invalid)?;
        let p = &mut writer.producer;
        match (self.step.take(), event) {
            (Some(Step::Request(q)), v2::Record::RingGranted(g))
                if !g.reused
                    && g.request == self.next
                    && g.sequence > p.sequence
                    && g.epochs == p.ring.grant.epochs
                    && g.geometry == q.expected =>
            {
                self.step = Some(Step::Source(q, bytes));
                Ok(Change::Waiting)
            }
            (Some(Step::Request(q)), v2::Record::RingRefused(r)) => {
                let next = self.next.checked_add(1).ok_or(Error::Exhausted)?;
                let retry = q.retry_exact(&bytes, next)?;
                p.sequence = r.sequence;
                if let Some(smaller) = retry {
                    self.next = next;
                    self.request(client, smaller)?;
                    Ok(Change::Waiting)
                } else {
                    self.done();
                    Ok(Change::Refused)
                }
            }
            (
                Some(Step::Mapped(pending) | Step::RefusalOnly(pending)),
                v2::Record::RingRefused(r),
            ) => {
                let old = pending.mapped.0.grant;
                if r.ring != Some(old.ring)
                    || r.request != old.request
                    || r.epochs != old.epochs
                    || r.sequence <= old.sequence
                {
                    return Err(Error::Stale);
                }
                p.sequence = r.sequence;
                self.done();
                Ok(Change::Refused)
            }
            (Some(Step::Mapped(pending)), v2::Record::RingReady(_)) => {
                let mut next = pending.ready(&bytes)?;
                let g = p.ring.grant;
                let drop_old = v2::Checked::new(
                    APP,
                    RingDiscard {
                        epochs: g.epochs,
                        ring: g.ring,
                    },
                )
                .map_err(|_| Error::Invalid)?
                .encode();
                p.replace_by(&mut next.producer)?;
                // No old slot is in flight. Presented carries only a frame
                // number. Keep those window obligations across the switch.
                // All old offers settled. The answered image fits this
                // larger ring, but none of its slots holds that image yet.
                next.producer.answered = p.answered;
                next.producer.pending = p.pending;
                *writer = next;
                self.deadline = None;
                self.write(client, drop_old, Step::Closing(g.ring))?;
                Ok(Change::Ready)
            }
            (Some(Step::Closing(old)), v2::Record::RingClosed(c))
                if c.ring == old
                    && c.epochs == p.ring.grant.epochs
                    && c.sequence > p.sequence
                    && c.reason == RingClosedReason::Discarded =>
            {
                p.sequence = c.sequence;
                self.done();
                Ok(Change::Closed)
            }
            _ => Err(Error::Stale),
        }
    }
}
