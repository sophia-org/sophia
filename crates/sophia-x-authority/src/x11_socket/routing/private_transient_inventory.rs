/// The places of the store below, counted where a sender can ask for one.
///
/// Every accepted motion or scroll holds a place until its record is gone, or
/// until its request ends without leaving one. The store therefore always has
/// room for an event that was taken.
///
/// GUARANTEED: no event is accepted for a client that already holds a third of
/// the places, counted by who receives the event and not by who sent it. While
/// one client does not read, the others have at least the rest, less one event
/// a sender that was accepted before a grab or a selection changed.
#[cfg(unix)]
struct PrivateTransientPlaces {
    share: usize,
    /// A leaf: nothing is acquired while it is held.
    left: Mutex<PrivateTransientPlacesLeft>,
}

#[cfg(unix)]
struct PrivateTransientPlacesLeft {
    free: usize,
    held: BTreeMap<AuthorityClientId, usize>,
    /// Senders refused since a place was last freed.
    refused: crate::NotifierRegistry,
}

#[cfg(unix)]
impl PrivateTransientPlaces {
    fn new(free: usize) -> Arc<Self> {
        Arc::new(Self {
            share: free / 3,
            left: Mutex::new(PrivateTransientPlacesLeft {
                free,
                held: BTreeMap::new(),
                refused: crate::NotifierRegistry::default(),
            }),
        })
    }

    /// Take a place for an event `recipient` is going to get. A sender refused
    /// here is noted under the same hold, so a place freed right afterwards
    /// wakes it.
    fn take(
        self: &Arc<Self>,
        recipient: AuthorityClientId,
        sender: Option<&PrivateRequestBarrier>,
    ) -> Option<PrivateTransientPlace> {
        let mut left = self.left.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if left.free == 0 || left.held.get(&recipient).is_some_and(|held| *held >= self.share) {
            if let Some(sender) = sender {
                left.refused.subscribe(sender.wake());
            }
            return None;
        }
        left.free -= 1;
        left.charge(recipient);
        Some(PrivateTransientPlace {
            places: Arc::clone(self),
            recipient,
        })
    }
}

#[cfg(unix)]
impl PrivateTransientPlacesLeft {
    fn charge(&mut self, recipient: AuthorityClientId) {
        *self.held.entry(recipient).or_default() += 1;
    }

    fn discharge(&mut self, recipient: AuthorityClientId) {
        if let Some(held) = self.held.get_mut(&recipient) {
            *held -= 1;
            if *held == 0 {
                self.held.remove(&recipient);
            }
        }
    }
}

/// One place, freed on drop. Never dropped under the common guard, because
/// freeing it wakes senders.
#[cfg(unix)]
struct PrivateTransientPlace {
    places: Arc<PrivateTransientPlaces>,
    recipient: AuthorityClientId,
}

#[cfg(unix)]
impl PrivateTransientPlace {
    /// Count this place for the client that really received the event, which a
    /// grab or a selection decides when it runs. Nobody is woken here: every
    /// refused sender is when this place becomes free.
    fn received_by(mut self, recipient: AuthorityClientId) -> Self {
        if recipient != self.recipient {
            let mut left =
                self.places.left.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            left.discharge(self.recipient);
            left.charge(recipient);
            drop(left);
            self.recipient = recipient;
        }
        self
    }
}

#[cfg(unix)]
impl Drop for PrivateTransientPlace {
    fn drop(&mut self) {
        let mut refused = {
            let mut left =
                self.places.left.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            left.free += 1;
            left.discharge(self.recipient);
            std::mem::take(&mut left.refused)
        };
        refused.notify_all();
    }
}

/// Request effects without a common hold. Storage is reserved before producer
/// exposure, and pending source custody stays here across an interrupted effect.
#[cfg(unix)]
struct PrivateTransientInventory {
    pending: Option<private_native::Transient>,
    records: Vec<PrivateTransientRecord>,
    cursor: usize,
}

#[cfg(unix)]
struct PrivateTransientRecord {
    source: private_native::Transient,
    custody: PrivateDeliveryCustody,
    /// Held for its drop: the place is free once this record is gone.
    _place: Option<PrivateTransientPlace>,
}

#[cfg(unix)]
impl PrivateTransientInventory {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            pending: None,
            records: Vec::with_capacity(capacity),
            cursor: 0,
        }
    }

    fn outstanding(&self) -> usize {
        self.records.len() + usize::from(self.pending.is_some())
    }

    /// Every record owes one until its delivery is answered.
    fn owes_visit(&self) -> bool {
        !self.records.is_empty()
    }

    /// One observation, after the caller charges and starts its watchdog.
    ///
    /// ANY ANSWER ENDS THE RECORD, handed over or not. The cell is written
    /// once, so nothing later can change what became of this event, and an
    /// answered event is not sent again. A record kept past its answer would
    /// take its place from every other client for as long as the service runs.
    fn observe_one(&mut self) -> Option<bool> {
        if self.records.is_empty() {
            return None;
        }
        self.cursor %= self.records.len();
        let index = self.cursor;
        self.cursor += 1;
        let custody = &self.records[index].custody;
        let answered = custody.completion.as_ref().is_some_and(|cell| cell.answer().is_some());
        // READ-ONLY ACCEPTANCE OBSERVATION OF THE VISIT ITSELF, taken after
        // this cell has actually been read. A progress counter says a visit
        // was reported; only this says the cell was looked at, which is the
        // difference between observing a pending delivery and claiming to.
        #[cfg(all(test, unix))]
        routing_tests::m3_acceptance::observed_transient_visit(
            custody.completion.as_ref(),
            custody.dispatch,
            answered,
        );
        if answered {
            self.records.remove(index);
        }
        Some(answered)
    }
}
