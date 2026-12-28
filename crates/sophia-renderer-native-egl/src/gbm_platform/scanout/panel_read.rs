//! One outstanding private picture read per frame context. Only the owning
//! scanout context can issue, poll or abandon it. No frame borrow survives.
use super::{NativeRenderTarget, PersistentXrgb8888GlPipeline};
use crate::exchange::{
    Observation, Uncertain,
    capture::{Picture, ReadFence, Reading, Sample, readers},
    copy_check,
};
use khronos_egl as egl;
use std::{cell::Cell, rc::Rc};

type Key = (egl::Display, egl::Context);
type Egl = egl::DynamicInstance<egl::EGL1_5>;

#[derive(Default)]
pub(super) struct PanelReads(Reads<Key, egl::Sync>);

impl PanelReads {
    pub(super) fn abandon(&mut self, egl: &Egl, display: egl::Display, context: egl::Context) {
        self.0.abandon(egl, (display, context));
    }

    pub(super) fn pending(&self) -> bool {
        !self.0.0.is_empty()
    }
    pub(super) fn contains(&self, display: egl::Display, context: egl::Context) -> bool {
        self.0.0.iter().any(|p| p.key == (display, context))
    }

    /// None skips before sampling. The closure must include the last sample.
    pub(super) fn issue(
        &mut self,
        egl: &Egl,
        display: egl::Display,
        target: &mut NativeRenderTarget,
        picture: Option<&Picture>,
        draw: impl FnOnce(&mut PersistentXrgb8888GlPipeline, &Sample<'_>) -> Result<(), Uncertain>,
    ) -> Result<Option<Observation>, Uncertain> {
        self.0
            .issue(egl, (display, target.egl_context), picture, |sample| {
                draw(&mut target.pipeline, sample)
            })
    }

    pub(super) fn observe(
        &mut self,
        egl: &Egl,
        display: egl::Display,
        target: &NativeRenderTarget,
    ) -> Option<Observation> {
        self.0.observe(egl, (display, target.egl_context))
    }
}

trait Api<K, S> {
    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }
    fn current(&self) -> Option<K>;
    fn create(&self, key: K) -> Result<S, Uncertain>;
    fn wait(&self, key: K, sync: S, flags: egl::Int, timeout: egl::Time) -> Option<egl::Int>;
    fn destroy(&self, key: K, sync: S) -> bool;
}

impl Api<Key, egl::Sync> for Egl {
    fn current(&self) -> Option<Key> {
        Some((self.get_current_display()?, self.get_current_context()?))
    }
    fn create(&self, key: Key) -> Result<egl::Sync, Uncertain> {
        // SAFETY: current submitting context, ordinary fence with no event attributes.
        unsafe { self.create_sync(key.0, egl::SYNC_FENCE as u32, &[egl::ATTRIB_NONE]) }
            .map_err(|_| Uncertain)
    }
    fn wait(
        &self,
        key: Key,
        sync: egl::Sync,
        flags: egl::Int,
        timeout: egl::Time,
    ) -> Option<egl::Int> {
        // SAFETY: the pending entry pairs this live sync with its creating display.
        unsafe { self.client_wait_sync(key.0, sync, flags, timeout) }.ok()
    }
    fn destroy(&self, key: Key, sync: egl::Sync) -> bool {
        // SAFETY: single removal from the creating display's pending collection.
        unsafe { self.destroy_sync(key.0, sync) }.is_ok()
    }
}

// Only a satisfied wait followed by confirmed destruction clears the sync.
struct Fence<S>(Rc<Cell<Option<S>>>);
impl<S> readers::sealed::Sealed for Fence<S> {}
impl<S: Copy> ReadFence for Fence<S> {
    fn inspect(&mut self) -> Observation {
        if self.0.get().is_none() {
            Observation::Complete
        } else {
            Observation::Pending
        }
    }
}

struct Pending<K, S: Copy> {
    key: K,
    sync: Rc<Cell<Option<S>>>,
    reading: Reading<Fence<S>>,
    until: std::time::Instant,
}

struct Reads<K, S: Copy>(Vec<Pending<K, S>>);
impl<K, S: Copy> Default for Reads<K, S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}
impl<K: Copy + Eq, S: Copy> Reads<K, S> {
    fn issue(
        &mut self,
        api: &impl Api<K, S>,
        key: K,
        picture: Option<&Picture>,
        draw: impl FnOnce(&Sample<'_>) -> Result<(), Uncertain>,
    ) -> Result<Option<Observation>, Uncertain> {
        let Some(picture) = picture else {
            return Ok(None);
        };
        if self.0.iter().any(|p| p.key == key) {
            return Ok(None);
        }
        if api.current() != Some(key) {
            return Err(Uncertain);
        }
        let sync = Rc::new(Cell::new(None));
        let until = api.now() + std::time::Duration::from_secs(2);
        let reading = picture.sample(|sample| {
            draw(&sample)?;
            if api.current() != Some(key) {
                return Err(Uncertain);
            }
            sync.set(Some(api.create(key)?));
            Ok(Fence(sync.clone()))
        })?;
        let pending = Pending {
            key,
            sync,
            reading,
            until,
        };
        Ok(Some(self.poll(api, pending, egl::SYNC_FLUSH_COMMANDS_BIT)))
    }

    fn take(&mut self, key: K) -> Option<Pending<K, S>> {
        let i = self.0.iter().position(|p| p.key == key)?;
        Some(self.0.swap_remove(i))
    }

    fn observe(&mut self, api: &impl Api<K, S>, key: K) -> Option<Observation> {
        let pending = self.take(key)?;
        Some(self.poll(api, pending, 0))
    }

    fn abandon(&mut self, api: &impl Api<K, S>, key: K) {
        if let Some(p) = self.take(key) {
            let _ = api.destroy(key, p.sync.get().unwrap());
        }
    }

    // Keep custody on the stack during every driver call, including unwind.
    fn poll(&mut self, api: &impl Api<K, S>, mut p: Pending<K, S>, flags: egl::Int) -> Observation {
        let sync = p.sync.get().unwrap();
        if api.current() != Some(p.key) {
            return Observation::Failed;
        }
        // Never promote a signal first observed after the custody deadline.
        let observed = if api.now() < p.until {
            copy_check::completed(api.wait(p.key, sync, flags, 0))
        } else {
            Observation::Failed
        };
        match observed {
            Observation::Pending if api.now() < p.until => {
                self.0.push(p);
                Observation::Pending
            }
            Observation::Complete if api.destroy(p.key, sync) && api.now() < p.until => {
                p.sync.set(None);
                p.reading.observe()
            }
            Observation::Failed | Observation::Pending => {
                let _ = api.destroy(p.key, sync);
                Observation::Failed
            }
            Observation::Complete => Observation::Failed,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/support/panel_read.rs"]
mod tests;
