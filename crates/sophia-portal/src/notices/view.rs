//! The presenter never writes. The sender learns only the terminal outcome.
use super::*;

pub(crate) struct Opened {
    grant: Arc<Grant>,
    sent: Option<(Identity, Arc<OnceLock<Outcome>>)>,
    reply: u64,
}

impl Grant {
    pub(crate) fn generation(&self) -> u64 {
        self.scope.generation
    }

    pub(crate) fn name(&self) -> &'static [u8] {
        match self.role {
            Role::Sender => b"notify-v1",
            Role::Presenter => b"notices-v1",
        }
    }

    pub(crate) fn open(self: &Arc<Self>, flags: u32) -> Result<Opened, Errno> {
        if flags != if self.role == Role::Sender { 2 } else { 0 } {
            return Err(Errno::EACCES);
        }
        if self.taken.swap(true, Ordering::AcqRel) {
            return Err(Errno::ESTALE);
        }
        self.desk.current(&self.scope, |q, _| {
            if self.role == Role::Presenter {
                if q.presenter.is_some() {
                    return Err(Errno::EAGAIN);
                }
                q.presenter = Some(self.scope.clone());
            }
            Ok(Opened {
                grant: self.clone(),
                sent: None,
                reply: 0,
            })
        })
    }
}

impl Opened {
    pub(crate) fn write(&mut self, offset: u64, bytes: &[u8]) -> Result<u32, Errno> {
        if self.grant.role != Role::Sender {
            return Err(Errno::EACCES);
        }
        if offset != 0 {
            return Err(Errno::EINVAL);
        }
        let publication = Publication::decode(bytes).map_err(|_| Errno::EINVAL)?;
        let id = publication.id;
        let scope = &self.grant.scope;
        if id.grant != scope.generation {
            return Err(Errno::EACCES);
        }
        if self.reply != 0 || !id.follows(self.sent.as_ref().map(|(last, _)| *last)) {
            return Err(Errno::ESTALE);
        }
        let result = Arc::new(OnceLock::new());
        let desk = &self.grant.desk;
        desk.settle();
        let transfer = desk.current(scope, |q, now| {
            q.post(scope, publication, bytes.len(), result.clone(), now)
        })?;
        self.sent = Some((id, result));
        if let Some(t) = transfer {
            // The registered recipient records both installation and refusal.
            drop(desk.coordinator.enqueue_at_revision(t, scope.revision));
        }
        Ok(bytes.len() as u32)
    }

    pub(crate) fn read(&mut self, offset: u64, count: u32) -> Result<Vec<u8>, Errno> {
        if offset != 0 || count != READ_BYTES {
            return Err(Errno::EINVAL);
        }
        let scope = &self.grant.scope;
        let desk = &self.grant.desk;
        desk.settle();
        match self.grant.role {
            Role::Sender => {
                if self.reply != 0 {
                    return Err(Errno::ESTALE);
                }
                let (id, result) = self.sent.as_ref().ok_or(Errno::EAGAIN)?;
                let bytes = desk.current(scope, |_, _| {
                    result
                        .get()
                        .ok_or(Errno::EAGAIN)?
                        .encode(*id)
                        .map_err(|_| Errno::EIO)
                })?;
                self.reply = id.generation;
                Ok(bytes.to_vec())
            }
            Role::Presenter => {
                let ticket = desk.current(scope, |q, _| {
                    if !q.presenter.as_ref().is_some_and(|p| Arc::ptr_eq(p, scope)) {
                        return Err(Errno::ESTALE);
                    }
                    let e = q
                        .entries
                        .front()
                        .filter(|e| e.lease.is_some())
                        .ok_or(Errno::EAGAIN)?;
                    Ok(e.ticket)
                })?;
                let bytes = desk
                    .with_front(ticket, |q, now| {
                        let e = q.entries.front().unwrap();
                        Display {
                            grant: scope.generation,
                            ticket,
                            generation: e.publication.id.generation,
                            source: e.sender.namespace.raw(),
                            remaining_ms: (e.expires - now) as u32,
                            notice: e.publication.notice.clone(),
                        }
                        .encode()
                        .map_err(|_| Errno::EIO)
                    })
                    .ok_or(Errno::EAGAIN)??;
                self.reply = ticket;
                Ok(bytes)
            }
        }
    }

    pub(crate) fn reply(&self) -> u64 {
        self.reply
    }

    pub(crate) fn deliver<T>(&self, reply: u64, send: impl FnOnce() -> T) -> Result<T, Errno> {
        if reply == 0 || reply != self.reply {
            return Err(Errno::ESTALE);
        }
        let desk = &self.grant.desk;
        match self.grant.role {
            Role::Sender => desk.current(&self.grant.scope, |_, _| Ok(send())),
            Role::Presenter => desk
                .with_front(reply, |q, _| {
                    let e = q.entries.front_mut().unwrap();
                    if e.displayed.is_none() {
                        let current = Arc::new(Displayed {
                            ticket: e.ticket,
                            presenter: self.grant.scope.generation,
                            labels: e.publication.notice.actions.len(),
                            expires: e.expires,
                            chosen: OnceLock::new(),
                        });
                        *desk.displayed.lock().map_err(|_| Errno::EIO)? = Arc::downgrade(&current);
                        e.displayed = Some(current);
                    }
                    Ok(send())
                })
                .ok_or(Errno::ESTALE)?,
        }
    }

    pub(crate) fn expire(&self) {
        let desk = &self.grant.desk;
        desk.settle();
        let _ = desk.current(&self.grant.scope, |_, _| Ok(()));
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        let scope = &self.grant.scope;
        if let Ok(mut q) = self.grant.desk.queue.lock() {
            if q.presenter.as_ref().is_some_and(|p| Arc::ptr_eq(p, scope)) {
                q.withdraw();
            } else {
                q.entries.retain(|e| !Arc::ptr_eq(&e.sender, scope));
            }
        }
    }
}
