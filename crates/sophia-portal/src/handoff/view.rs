//! Per-open state. Only this connection can supply a descriptor channel.
use super::*;

pub(crate) struct Opened {
    grant: Arc<Grant>,
    state: Step,
}
enum Step {
    Initial,
    Offered,
    Submitted(Receiver<Result<(), Failure>>),
    Receipt(Box<PortalAccessLease>),
    Cancelled { _side: Option<Arc<OwnedFd>> },
    End,
}

impl Grant {
    pub(crate) fn open(self: &Arc<Self>) -> Result<Opened, Errno> {
        let source = &self.sink.source;
        if self.taken.swap(true, Ordering::AcqRel) {
            return Err(Errno::ESTALE);
        }
        if source
            .fence
            .execute(source.revision, source.deadline, || source.authorized())
            != Some(true)
        {
            return Err(Errno::EACCES);
        }
        Ok(Opened {
            grant: self.clone(),
            state: Step::Initial,
        })
    }
}

impl Opened {
    pub(crate) fn receipt(&self) -> bool {
        matches!(self.state, Step::Receipt(_))
    }

    pub(crate) fn read(&mut self, offset: u64, count: u32, paired: bool) -> Result<Vec<u8>, Errno> {
        if offset != 0 || count != READ_BYTES {
            return Err(Errno::EINVAL);
        }
        let source = &self.grant.sink.source;
        match &self.state {
            Step::Initial => {
                if !source.live() {
                    return Err(Errno::ESTALE);
                }
                if source.offer.identity().operation.file() && !paired {
                    return Err(Errno::EAGAIN);
                }
                self.state = Step::Offered;
                self.deliver(false, || source.offer.encode())
            }
            Step::Submitted(result) => {
                match result.try_recv() {
                    Ok(Ok(())) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => return Err(Errno::EAGAIN),
                    _ => {
                        self.state = Step::End;
                        return Err(Errno::EACCES);
                    }
                }
                let (lease, bytes) = self
                    .grant
                    .sink
                    .receipt
                    .lock()
                    .map_err(|_| Errno::EIO)?
                    .take()
                    .ok_or(Errno::ESTALE)?;
                self.state = Step::Receipt(Box::new(lease));
                self.deliver(true, || bytes)
            }
            _ => Err(Errno::ESTALE),
        }
    }

    pub(crate) fn deliver<T>(&self, receipt: bool, send: impl FnOnce() -> T) -> Result<T, Errno> {
        let source = &self.grant.sink.source;
        match &self.state {
            Step::Offered if !receipt => source
                .fence
                .execute(source.revision, source.deadline, || {
                    source.authorized().then(send)
                })
                .flatten(),
            Step::Receipt(lease) if receipt => lease.with_access(send),
            _ => None,
        }
        .ok_or(Errno::ESTALE)
    }

    pub(crate) fn select(
        &mut self,
        offset: u64,
        bytes: &[u8],
        side: Option<&Arc<OwnedFd>>,
    ) -> Result<u32, Errno> {
        if !matches!(self.state, Step::Offered) {
            return Err(Errno::ESTALE);
        }
        self.state = Step::End;
        let source = &self.grant.sink.source;
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        let selected = source
            .offer
            .decode_selection(bytes)
            .map_err(|_| Errno::EINVAL)?;
        if selected.index() == 0 {
            source.cancel();
            // The peer checks for premature EOF until it reads Rwrite on the other socket.
            self.state = Step::Cancelled {
                _side: side.cloned(),
            };
            return Ok(40);
        }
        source
            .fence
            .execute(source.revision, source.deadline, || {
                if !source.authorized()
                    || source.offer.identity().operation.file() != side.is_some()
                {
                    return Err(Errno::EACCES);
                }
                #[cfg(all(
                    feature = "portal-transport",
                    target_os = "linux",
                    target_pointer_width = "64",
                    target_has_atomic = "64"
                ))]
                if let (Kind::File(local), Some(side)) = (&source.item.0, side)
                    && !local.ready(side)
                {
                    return Err(Errno::EINVAL);
                }
                let mut slot = source.active.lock().map_err(|_| Errno::EIO)?;
                if !slot.live || slot.selected.is_some() {
                    return Err(Errno::ESTALE);
                }
                slot.side = side.cloned();
                slot.selected = Some(selected);
                Ok(())
            })
            .ok_or(Errno::ESTALE)??;
        let transfer = source.transfer(usize::from(selected.index() - 1), selected.declared());
        self.state = Step::Submitted(
            self.grant
                .coordinator
                .enqueue_at_revision(transfer, source.revision),
        );
        Ok(40)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.grant.sink.source.cancel();
    }
}
