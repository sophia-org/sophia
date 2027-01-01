//! The two targets share a single helper, source debit and exit receipt.
//! Keep the helper's command socket private. Both receivers can borrow
//! readiness, but only the current loan owns a job.
use super::*;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, Mutex};

pub(super) enum Access {
    Single(Worker),
    Paired(Arc<Channel>),
}

pub(super) struct Channel {
    readiness: OwnedFd,
    worker: Mutex<Worker>,
}

impl Access {
    pub(super) fn fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Single(worker) => worker.fd(),
            Self::Paired(channel) => channel.readiness.as_fd(),
        }
    }

    pub(super) fn with_worker<T>(
        &mut self,
        call: impl FnOnce(&mut Worker) -> io::Result<T>,
    ) -> io::Result<T> {
        match self {
            Self::Single(worker) => call(worker),
            Self::Paired(channel) => {
                // A concurrent turn is a custody error. Never wait on a sibling.
                let mut worker = channel
                    .worker
                    .try_lock()
                    .map_err(|_| io::ErrorKind::BrokenPipe)?;
                call(&mut worker)
            }
        }
    }
}

impl PullPanel {
    /// Reserve both pairs before launching the producer. Target 0 is the
    /// permanent bar. Target 1 can be rebound only by the allocation owner.
    pub fn prepare_with_popout(
        grant: Grant,
        budget: &PanelBudget,
    ) -> Result<(Self, PullExit), Failure> {
        if grant.scope.target != Target::Component(SurfaceId::new(0, 1))
            || grant.queue_bytes != Receiver::<Pull>::source_charge(grant.capacity)?
        {
            return Err(Failure::Invalid);
        }
        let count = budget.sources.reserve(1).map_err(|_| Failure::Budget)?;
        let [mut funds] = Funding::resident([grant], &budget.bytes, None)?;
        let slot = QueueCharge::bind_source(&mut funds.queue, count).ok_or(Failure::Invalid)?;
        let mut child = grant;
        child.scope.target = Target::Component(SurfaceId::new(1, 1));
        let [other] = Funding::resident([child], &budget.bytes, Some(&funds.queue))?;
        Self::start_pair(funds, other, slot, budget)
    }

    pub(super) fn start_pair(
        funds: Funding<crate::window_image::disposal::Ticket>,
        other: Funding<crate::window_image::disposal::Ticket>,
        slot: Arc<super::super::queue::SourceSlot>,
        budget: &PanelBudget,
    ) -> Result<(Self, PullExit), Failure> {
        let grant = funds.grant;
        let wake = Arc::new(std::sync::OnceLock::<sophia_wake::Notifier>::new());
        let build = |funds| {
            let notify = wake.clone();
            Receiver::build(
                Pull::default(),
                funds,
                move || {
                    if let Some(w) = notify.get() {
                        w.notify()
                    }
                },
                |images, allowance, charge, ticket| {
                    images.reserve_intake(
                        grant.capacity,
                        allowance,
                        ticket,
                        Box::new((charge, slot.clone())),
                    )
                },
            )
        };
        let mut bar = build(funds)?;
        let mut popout = build(other)?;
        Receiver::pin_panel([&mut bar, &mut popout].into_iter())?;
        let hold = Quarantine::new(4);
        let retired = hold.clone();
        let debit = bar._queue.clone();
        let [a, b] = bar.free.as_mut_slice() else {
            return Err(Failure::Unbacked);
        };
        let [c, d] = popout.free.as_mut_slice() else {
            return Err(Failure::Unbacked);
        };
        let (worker, file, exit) = Worker::start_four(
            [
                a.unfilled_mapping().ok_or(Failure::Unbacked)?,
                b.unfilled_mapping().ok_or(Failure::Unbacked)?,
                c.unfilled_mapping().ok_or(Failure::Unbacked)?,
                d.unfilled_mapping().ok_or(Failure::Unbacked)?,
            ],
            move || {
                retired.reaped();
                drop(debit);
            },
        )
        .map_err(|_| Failure::Unbacked)?;
        // No fallible operations between launch and covering every mapping.
        for image in [a, b, c, d] {
            image.protect_intake(hold.clone());
        }
        let channel = Arc::new(Channel {
            readiness: worker
                .fd()
                .try_clone_to_owned()
                .map_err(|_| Failure::Unbacked)?,
            worker: Mutex::new(worker),
        });
        bar.input.as_mut().expect("fresh bar").worker = Some(Access::Paired(channel.clone()));
        popout.input.as_mut().expect("fresh popout").worker = Some(Access::Paired(channel));
        Ok((
            Self {
                budget: budget.clone(),
                source: Some(file),
                reservation: None,
                peer: None,
                grant,
                receiver: bar,
                popout: Some(popout),
                wake,
            },
            exit,
        ))
    }

    pub fn supports_popout(&self) -> bool {
        self.popout.is_some()
    }
}
