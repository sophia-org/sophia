/// The places of the store below, counted where a sender can ask for one.
///
/// Every accepted motion or scroll holds a place until its record is gone, or
/// until its request ends without leaving one. The store therefore always has
/// room for an event that was taken.
#[cfg(unix)]
struct PrivateTransientPlaces {
    /// A leaf: nothing is acquired while it is held.
    left: Mutex<PrivateTransientPlacesLeft>,
}

#[cfg(unix)]
struct PrivateTransientPlacesLeft {
    free: usize,
    /// Senders refused since a place was last freed.
    refused: crate::NotifierRegistry,
}

#[cfg(unix)]
impl PrivateTransientPlaces {
    fn new(free: usize) -> Arc<Self> {
        Arc::new(Self {
            left: Mutex::new(PrivateTransientPlacesLeft {
                free,
                refused: crate::NotifierRegistry::default(),
            }),
        })
    }

    /// Take a place. A sender refused here is noted under the same hold, so
    /// a place freed right afterwards wakes it.
    fn take(
        self: &Arc<Self>,
        sender: Option<&PrivateRequestBarrier>,
    ) -> Option<PrivateTransientPlace> {
        let mut left = self.left.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if left.free == 0 {
            if let Some(sender) = sender {
                left.refused.subscribe(sender.wake());
            }
            return None;
        }
        left.free -= 1;
        Some(PrivateTransientPlace(Arc::clone(self)))
    }
}

/// One place, freed on drop. Never dropped under the common guard, because
/// freeing it wakes senders.
#[cfg(unix)]
struct PrivateTransientPlace(Arc<PrivateTransientPlaces>);

#[cfg(unix)]
impl Drop for PrivateTransientPlace {
    fn drop(&mut self) {
        let mut refused = {
            let mut left = self.0.left.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            left.free += 1;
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

    fn owes_visit(&self) -> bool {
        self.records.iter().any(|record| {
            record.custody.owes_handover()
                || (record.custody.dispatch == PrivateDispatchPhase::Enqueued
                    && record.custody.outcome_seen.is_none())
        })
    }

    /// One observation, after the caller charges and starts its watchdog.
    /// A failed/unknown write remains owned. Only the exact cell's established
    /// flush or recipient termination permits dropping this non-ledger effect.
    fn observe_one(&mut self) -> Option<bool> {
        if self.records.is_empty() {
            return None;
        }
        self.cursor %= self.records.len();
        let index = self.cursor;
        self.cursor += 1;
        let custody = &mut self.records[index].custody;
        if custody.dispatch != PrivateDispatchPhase::Enqueued {
            return Some(false);
        }
        let seen = custody.completion.as_ref().and_then(|cell| cell.answer());
        // READ-ONLY ACCEPTANCE OBSERVATION OF THE VISIT ITSELF, taken after
        // this cell has actually been read. A progress counter says a visit
        // was reported; only this says the cell was looked at, which is the
        // difference between observing a pending delivery and claiming to.
        #[cfg(all(test, unix))]
        routing_tests::m3_acceptance::observed_transient_visit(
            custody.completion.as_ref(),
            custody.dispatch,
            seen.is_some(),
        );
        let Some(answer) = seen else {
            return Some(false);
        };
        custody.outcome_seen = Some(answer.outcome);
        if matches!(
            answer.outcome,
            AuthorityInputDeliveryOutcome::Flushed
                | AuthorityInputDeliveryOutcome::ClientDisconnected
        ) {
            self.records.remove(index);
            Some(true)
        } else {
            Some(false)
        }
    }
}
