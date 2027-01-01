//! One isolated intake job per accepted offer. Only the trusted service
//! dispatches and receives commands. The producer supplies a full picture
//! in its own fixed-size source and has no path to the helper or its images.
use super::*;
use crate::window_image::disposal::Quarantine;
pub use sophia_linux_peer::intake::Exit as PullExit;
use sophia_linux_peer::intake::{Job, Worker};
use std::os::fd::BorrowedFd;

mod paired;
use paired::Access;
#[cfg(feature = "experimental-output-bindings")]
mod outputs;
#[cfg(feature = "experimental-output-bindings")]
pub use outputs::OutputPullPanels;

#[derive(Default)]
pub struct Pull {
    worker: Option<Access>,
    jobs: u64,
    completed: u64,
    copied: u64,
    reads: u64,
}

impl Input for Pull {
    fn intake(&mut self) -> Option<&mut Pull> {
        Some(self)
    }
    fn try_receive(&mut self, _: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl std::os::fd::AsFd for Pull {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.worker.as_ref().expect("initialized").fd()
    }
}

/// A fixed, single-output allocation prepared before producer exec. Its
/// grant, epoch, dimensions and surface must match the authenticated
/// allocation exactly. The descriptor is the only thing given to the peer.
pub struct PullPanel {
    budget: PanelBudget,
    source: Option<std::fs::File>,
    reservation: Option<crate::LaunchReservation>,
    peer: Option<(u32, crate::LaunchCustody)>,
    pub(crate) grant: Grant,
    pub(crate) receiver: Receiver<Pull>,
    pub(crate) popout: Option<Receiver<Pull>>,
    pub(crate) wake: std::sync::Arc<std::sync::OnceLock<sophia_wake::Notifier>>,
}

impl PullPanel {
    /// Consume the prepared source exactly once. The same supervisor
    /// must subsequently prove custody of this exact launch reservation.
    #[cfg(any(test, feature = "test-support"))]
    pub fn reserve_launch(
        &mut self,
        generation: u64,
    ) -> io::Result<(
        std::os::unix::net::UnixStream,
        crate::LaunchChannel,
        i32,
        super::Writer,
    )> {
        use std::os::fd::AsRawFd;
        let (relay, mut channel) = crate::LaunchChannel::reserve(generation)?;
        let file = self.source.as_ref().ok_or(io::ErrorKind::AlreadyExists)?;
        let fd = file.as_raw_fd();
        if fd < 3 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let writer = self
            .receiver
            .before_writer_handoff(1)
            .ok_or(io::ErrorKind::AlreadyExists)?;
        self.reservation = Some(channel.reservation());
        channel.panel_source = self.source.take().map(Into::into);
        Ok((relay, channel, fd, writer))
    }

    /// Attach to the real launch coordinator's single-use channel. The
    /// producer may keep aliases, so no local retirement can refund the
    /// source or its slot after handing the channel to the launch worker.
    pub fn attach(&mut self, channel: &mut crate::LaunchChannel) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let file = self.source.as_ref().ok_or(io::ErrorKind::AlreadyExists)?;
        if file.as_raw_fd() < 3 || channel.companion_count() != 0 || self.reservation.is_some() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !self.receiver._queue.expose() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        self.reservation = Some(channel.reservation());
        channel.panel_source = self.source.take().map(Into::into);
        Ok(())
    }

    pub fn bind_supervisor(
        &mut self,
        supervisor: &mut crate::ProcessSupervisor,
    ) -> io::Result<crate::LaunchCustody> {
        if self.peer.is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let reservation = self
            .reservation
            .as_ref()
            .ok_or(io::ErrorKind::InvalidInput)?;
        let custody = supervisor
            .launch_custody(reservation, crate::ProtectionDomainRole::MetadataShell)?
            .ok_or(io::ErrorKind::PermissionDenied)?;
        let pid = supervisor.peer_id().ok_or(io::ErrorKind::NotConnected)?;
        self.peer = Some((pid, custody.clone()));
        Ok(custody)
    }

    pub(crate) fn matches(&self, pid: u32, budget: &PanelBudget) -> bool {
        let Some((expected, custody)) = &self.peer else {
            return false;
        };
        pid == *expected
            && self.budget.bytes.same_account(&budget.bytes)
            && self.budget.sources.same_account(&budget.sources)
            && self.source.is_none()
            && custody.is_live().unwrap_or(false)
    }

    pub fn prepare(grant: Grant, budget: &PanelBudget) -> Result<(Self, PullExit), Failure> {
        if !matches!(grant.scope.target, Target::Component(_)) {
            return Err(Failure::Invalid);
        }
        let source = budget.sources.reserve(1).map_err(|_| Failure::Budget)?;
        let wake = std::sync::Arc::new(std::sync::OnceLock::<sophia_wake::Notifier>::new());
        let notify = wake.clone();
        let (receiver, file, exit) = Receiver::open_pull(
            grant,
            &budget.bytes,
            move || {
                if let Some(w) = notify.get() {
                    w.notify()
                }
            },
            Some(source),
        )?;
        Ok((
            Self {
                budget: budget.clone(),
                source: Some(file),
                reservation: None,
                peer: None,
                grant,
                receiver,
                popout: None,
                wake,
            },
            exit,
        ))
    }
}

impl Receiver<Pull> {
    /// Reserve exactly the same page allowance for a source and either destination.
    pub fn source_charge(capacity: usize) -> Result<u64, Failure> {
        let extent =
            sophia_linux_peer::ResidentPixels::extent(capacity).map_err(|_| Failure::Invalid)?;
        Ok(image_charge(capacity, extent))
    }

    /// Mark the first possibly successful transfer of a window source.
    /// Neither helper reap nor closing the producer connection retires it.
    pub fn expose_window_source(&mut self) -> Result<(), Failure> {
        if matches!(self.grant.scope.target, Target::Window(_)) && self._queue.expose() {
            Ok(())
        } else {
            Err(Failure::Stale)
        }
    }

    /// Set up an independently polled channel in the protected guest.
    /// The source allowance replaces the stream reservation. The enclosing
    /// supervisor must separately confine all tasks and source aliases.
    pub fn pull(
        grant: Grant,
        budget: &ImageBudget,
        released: impl Fn() + Send + Sync + 'static,
    ) -> Result<(Self, std::fs::File, PullExit), Failure> {
        Self::open_pull(grant, budget, released, None)
    }
    fn open_pull(
        grant: Grant,
        budget: &ImageBudget,
        released: impl Fn() + Send + Sync + 'static,
        source: Option<ImageCharge>,
    ) -> Result<(Self, std::fs::File, PullExit), Failure> {
        if grant.queue_bytes != Self::source_charge(grant.capacity)? {
            return Err(Failure::Invalid);
        }
        let [mut funds] = Funding::resident([grant], budget, None)?;
        let slot = match source {
            Some(count) => {
                Some(QueueCharge::bind_source(&mut funds.queue, count).ok_or(Failure::Invalid)?)
            }
            None => None,
        };
        let input = Pull::default();
        let mut rx = Self::build(
            input,
            funds,
            released,
            |images, allowance, charge, ticket| {
                images.reserve_intake(
                    grant.capacity,
                    allowance,
                    ticket,
                    Box::new((charge, slot.clone())),
                )
            },
        )?;
        Self::pin_destinations(std::iter::once(&mut rx), |_| true)?;
        let [a, b] = rx.free.as_mut_slice() else {
            return Err(Failure::Unbacked);
        };
        let hold = Quarantine::new(2);
        let retired = hold.clone();
        let debit = rx._queue.clone();
        let (worker, source, exit) = Worker::start(
            [
                a.unfilled_mapping().ok_or(Failure::Unbacked)?,
                b.unfilled_mapping().ok_or(Failure::Unbacked)?,
            ],
            move || {
                retired.reaped();
                drop(debit);
            },
        )
        .map_err(|_| Failure::Unbacked)?;
        a.protect_intake(hold.clone());
        b.protect_intake(hold);
        rx.input.as_mut().expect("fresh channel").worker = Some(Access::Single(worker));
        Ok((rx, source, exit))
    }

    /// Register only while waiting for a completion. A separate deadline
    /// remains armed even when the process never acknowledges startup.
    pub fn pull_fd(&self) -> BorrowedFd<'_> {
        self.input
            .as_ref()
            .and_then(|p| p.worker.as_ref())
            .expect("open intake")
            .fd()
    }

    pub fn pull_counts(&self) -> (u64, u64, u64, u64) {
        let p = self.input.as_ref().expect("open intake");
        (p.jobs, p.completed, p.copied, p.reads)
    }

    pub(crate) fn wrap<J: Input>(self, wrap: impl FnOnce(Pull) -> J) -> Receiver<J> {
        let Receiver {
            input,
            _queue,
            grant,
            free,
            incoming,
            accepted_layout,
            current,
            retiring,
            history,
            last,
            last_transfer,
            repaint,
            opaque,
        } = self;
        Receiver {
            input: input.map(wrap),
            _queue,
            grant,
            free,
            incoming,
            accepted_layout,
            current,
            retiring,
            history,
            last,
            last_transfer,
            repaint,
            opaque,
        }
    }
}

impl<I: Input> Receiver<I> {
    pub fn dispatch_pull(&mut self, scope: Scope) -> Result<(), Failure> {
        self.check(scope)?;
        let pending = self.incoming.as_mut().expect("checked");
        let input = self
            .input
            .as_mut()
            .and_then(Input::intake)
            .ok_or(Failure::Invalid)?;
        if pending.complete() || input.jobs != input.completed {
            return Err(Failure::Busy);
        }
        let area = pending.request.area;
        let layout = pending.offer.layout;
        let command = Job {
            format: layout.format,
            stride: layout.stride,
            area: [
                area.x as u32,
                area.y as u32,
                area.width as u32,
                area.height as u32,
            ],
            deadline: pending.offer.deadline,
        };
        let dest = pending.storage.intake_mapping().ok_or(Failure::Unbacked)?;
        if let Err(e) = input
            .worker
            .as_mut()
            .expect("initialized")
            .with_worker(|worker| worker.begin(dest, command))
        {
            self.close();
            return Err(if e.kind() == io::ErrorKind::TimedOut {
                Failure::Deadline
            } else {
                Failure::Link
            });
        }
        input.jobs += 1;
        Ok(())
    }
}

impl Pull {
    pub(super) fn finish(&mut self, pending: &mut Incoming, now: Instant) -> Result<Step, Failure> {
        if self.jobs == self.completed {
            return if now >= pending.offer.deadline {
                Err(Failure::Deadline)
            } else {
                Ok(Step::Waiting)
            };
        }
        let dest = pending.storage.intake_mapping().ok_or(Failure::Unbacked)?;
        let report = match self
            .worker
            .as_mut()
            .expect("initialized")
            .with_worker(|worker| worker.finish(dest))
        {
            Ok(r) => r,
            Err(e) => {
                return match e.kind() {
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        if now < pending.offer.deadline =>
                    {
                        Ok(Step::Waiting)
                    }
                    io::ErrorKind::WouldBlock
                    | io::ErrorKind::Interrupted
                    | io::ErrorKind::TimedOut => Err(Failure::Deadline),
                    io::ErrorKind::InvalidData => Err(Failure::Format),
                    _ => Err(Failure::Link),
                };
            }
        };
        if report.copied != pending.request.bytes as u64 {
            return Err(Failure::WrongTransfer);
        }
        self.completed += 1;
        self.copied = self.copied.saturating_add(report.copied);
        self.reads = self.reads.saturating_add(report.reads);
        pending.pulled(report.opaque);
        Ok(Step::Complete)
    }
}

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
#[path = "../../tests/support/pull_source.rs"]
mod test_source;

impl<I: Input> Receiver<I> {
    /// The helper finished, but the opening or Configure retired during the read.
    /// Its target has no baseline after the write. Preserve the old image
    /// and force a complete repair before accepting another update.
    pub fn discard_complete(&mut self, scope: Scope) -> Result<(), Failure> {
        self.check(scope)?;
        if !self.incoming.as_ref().is_some_and(Incoming::complete) {
            return Err(Failure::Incomplete);
        }
        let incoming = self.incoming.take().expect("checked completion");
        debug_assert!(incoming.storage.holds().is_none());
        self.free.push(incoming.storage);
        self.history = WindowImageChanges::default();
        self.repaint = true;
        Ok(())
    }
}
