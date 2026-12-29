#![cfg(test)]
//! Descriptor identity and generation custody only. The two sockets stand in
//! for prechecked worker targets. No import or GPU is involved.
use super::super::{
    Observation, Worker,
    readers::{Readers, sealed},
};
use super::*;
use sophia_wake::Wake;
use std::{os::unix::net::UnixStream, sync::mpsc::sync_channel};

struct Fence;
impl sealed::Sealed for Fence {}
impl ReadFence for Fence {
    fn inspect(&mut self) -> Observation {
        Observation::Complete
    }
}
fn targets() -> Arc<Targets> {
    let (a, b) = UnixStream::pair().unwrap();
    let l = Layout {
        width: 128,
        height: 32,
        pitch: 512,
        bytes: 16384,
    };
    let r = Layout {
        pitch: 768,
        bytes: 24576,
        ..l
    };
    assert!(Targets::new((a.as_fd(), l), (b.as_fd(), Layout { bytes: 24575, ..r })).is_none());
    assert!(Targets::new((a.as_fd(), l), (b.as_fd(), Layout { width: 127, ..r })).is_none());
    Arc::new(Targets::new((a.as_fd(), l), (b.as_fd(), r)).unwrap())
}

fn worker() -> Worker {
    let wake = Wake::new().unwrap();
    Worker {
        readers: Arc::new(Readers::new(wake.notifier())),
        until: Default::default(),
        commands: sync_channel(1).1,
        reports: sync_channel(1).0,
        wake: wake.notifier(),
    }
}
fn picture(w: &Worker, slot: Slot) -> Picture {
    w.readers
        .publish(Job { serial: 1, slot }, &sync_channel(1).0)
        .unwrap()
}

#[test]
fn sample_requires_the_exact_read_and_uses_that_slots_own_pitch() {
    let t = targets();
    let w = worker();
    let other = worker();
    assert!(w.bind_targets(&t));
    assert!(!w.bind_targets(&targets()));
    let visible = Visibility::default();
    let a = picture(&w, Slot::A);
    let b = picture(&w, Slot::B);
    let foreign = picture(&other, Slot::A);
    assert!(foreign.panel_view(&visible).is_none());
    let va = a.panel_view(&visible).unwrap();
    let vb = b.panel_view(&visible).unwrap();
    assert_eq!(va.size(), (128, 32));
    for (reader, expected) in [(&a, Some(512)), (&b, None), (&foreign, None)] {
        let mut read = reader
            .sample(|sample| {
                let frame = va.plane(&sample);
                assert_eq!(frame.map(|f| f.planes[0].unwrap().stride), expected);
                Ok(Fence)
            })
            .unwrap();
        assert_eq!(read.observe(), Observation::Complete);
    }
    let mut read = b
        .sample(|sample| {
            let f = vb.plane(&sample).unwrap();
            assert_eq!(
                (f.format, f.modifier, f.plane_count),
                (u32::from_le_bytes(*b"XR24"), 0, 1)
            );
            let plane = f.planes[0].unwrap();
            assert_eq!((plane.stride, plane.offset), (768, 0));
            assert!(
                rustix::io::fcntl_getfd(plane.fd)
                    .unwrap()
                    .contains(rustix::io::FdFlags::CLOEXEC)
            );
            Ok(Fence)
        })
        .unwrap();
    assert_eq!(read.observe(), Observation::Complete);
}

#[test]
fn queued_view_cannot_begin_a_sample_after_lock_or_stop() {
    let t = targets();
    let w = worker();
    assert!(w.bind_targets(&t));
    let visible = Visibility::default();
    let a = picture(&w, Slot::A);
    let queued = a.panel_view(&visible).unwrap().clone();
    visible.revoke();
    assert!(a.panel_view(&visible).is_none());
    assert!(!queued.visible());
    let mut read = a
        .sample(|sample| {
            assert!(queued.plane(&sample).is_none());
            Ok(Fence)
        })
        .unwrap();
    assert_eq!(read.observe(), Observation::Complete);
    let fresh = Visibility::default();
    assert!(!fresh.same(&visible));
    assert!(!queued.visible());
}

#[test]
fn retained_view_and_pending_fence_each_prevent_reuse_but_weak_table_does_not() {
    let t = targets();
    let plane = Arc::downgrade(&t.0[0]);
    let w = worker();
    assert!(w.bind_targets(&t));
    let a = picture(&w, Slot::A);
    let view = a.panel_view(&Visibility::default()).unwrap();
    drop(a);
    assert!(!w.readers.free(Slot::A));
    let mut read = view.picture().sample(|_| Ok(Fence)).unwrap();
    drop(view);
    assert!(!w.readers.free(Slot::A));
    assert_eq!(read.observe(), Observation::Complete);
    assert!(w.readers.free(Slot::A));
    drop(t);
    assert!(plane.upgrade().is_none());
}
