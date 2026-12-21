//! Seat-wide capacity and per-namespace switches shared by input adapters.
//! Neither a switch nor a slot is a grant. Each adapter checks its own policy.
use crate::Capacity;
use sophia_protocol::{NamespaceId, SeatId};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Weak,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Owned by Session. Closing a namespace drops its only strong reference.
pub struct InjectionSeat {
    seat: SeatId,
    used: Arc<AtomicUsize>,
    enabled: BTreeMap<NamespaceId, Arc<()>>,
}

#[derive(Clone, Debug)]
pub struct InjectionSwitch {
    seat: SeatId,
    namespace: NamespaceId,
    used: Arc<AtomicUsize>,
    generation: Weak<()>,
}

/// One reservation per live connection, independent of its open files.
#[derive(Debug)]
pub struct InjectorSlot(InjectionSwitch);

impl InjectionSeat {
    pub fn new(seat: SeatId) -> Self {
        Self {
            seat,
            used: Arc::default(),
            enabled: BTreeMap::new(),
        }
    }

    pub fn enable(&mut self, namespace: NamespaceId) -> Option<InjectionSwitch> {
        if !self.seat.is_valid()
            || !namespace.is_valid()
            || (self.enabled.len() >= 1024 && !self.enabled.contains_key(&namespace))
        {
            return None;
        }
        self.enabled.entry(namespace).or_default();
        self.switch(namespace)
    }

    pub fn switch(&self, namespace: NamespaceId) -> Option<InjectionSwitch> {
        Some(InjectionSwitch {
            seat: self.seat,
            namespace,
            used: self.used.clone(),
            generation: Arc::downgrade(self.enabled.get(&namespace)?),
        })
    }

    pub fn disable(&mut self, namespace: NamespaceId) {
        self.enabled.remove(&namespace);
    }
}

impl InjectionSwitch {
    pub fn open(&self) -> bool {
        self.generation.strong_count() != 0
    }

    pub fn reserve(&self, seat: SeatId, namespace: NamespaceId) -> Option<InjectorSlot> {
        if self.seat != seat || self.namespace != namespace || !self.open() {
            return None;
        }
        self.used
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < Capacity::PLANNED.grants).then_some(n + 1)
            })
            .ok()?;
        let slot = InjectorSlot(self.clone());
        self.open().then_some(slot)
    }
}

impl InjectorSlot {
    pub fn active(&self) -> bool {
        self.0.open()
    }
}

impl Drop for InjectorSlot {
    fn drop(&mut self) {
        self.0.used.fetch_sub(1, Ordering::Relaxed);
    }
}
