//! Serializes a security transition with a recipient's actual effect. No
//! network operation or source-payload wait belongs inside the guarded call.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

#[derive(Clone)]
pub struct PortalExecutionFence {
    state: Arc<Mutex<State>>,
    origin: Instant,
    clipboard_slots: Arc<AtomicUsize>,
}
struct State {
    revision: u64,
    blocked: bool,
    closed: bool,
}
impl Default for PortalExecutionFence {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                revision: 1,
                blocked: false,
                closed: false,
            })),
            origin: Instant::now(),
            clipboard_slots: Arc::default(),
        }
    }
}
// Release may run while the fence is held, so it must never lock the fence.
pub(crate) struct ClipboardSlot(Arc<AtomicUsize>);
impl Drop for ClipboardSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl PortalExecutionFence {
    /// V2 trial. Count a full object even when the source only knows a lower bound.
    pub(crate) fn reserve_clipboard(&self) -> Option<Arc<ClipboardSlot>> {
        self.clipboard_slots
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                (used < 8).then_some(used + 1)
            })
            .ok()?;
        Some(Arc::new(ClipboardSlot(self.clipboard_slots.clone())))
    }

    pub fn now_msec(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
    pub fn revision(&self) -> u64 {
        self.state.lock().map_or(0, |s| s.revision)
    }
    pub fn live(&self) -> bool {
        self.state.lock().is_ok_and(|s| !s.blocked && !s.closed)
    }
    /// Returns only after any earlier guarded recipient effect has finished.
    pub fn block(&self) {
        self.transition(true, false);
    }
    pub fn unblock(&self) {
        self.transition(false, false);
    }
    pub fn close(&self) {
        self.transition(true, true);
    }
    fn transition(&self, blocked: bool, closed: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.closed |= closed;
            state.blocked = blocked;
            if let Some(revision) = state.revision.checked_add(1) {
                state.revision = revision;
            } else {
                state.closed = true;
            }
        }
    }
    /// The caller still checks namespace custody and source identity within
    /// `effect`. A failed mutex, old interval or expired deadline runs nothing.
    pub fn execute<T>(
        &self,
        revision: u64,
        deadline_msec: u64,
        effect: impl FnOnce() -> T,
    ) -> Option<T> {
        let state = self.state.lock().ok()?;
        if state.closed
            || state.blocked
            || state.revision != revision
            || self.now_msec() >= deadline_msec
        {
            return None;
        }
        let result = effect();
        drop(state);
        Some(result)
    }
}
