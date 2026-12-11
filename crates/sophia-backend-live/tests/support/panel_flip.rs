#![cfg(test)]
use super::*;

fn handle<T: drm::control::ResourceHandle>(n: u32) -> T {
    drm::control::from_u32(n).unwrap()
}

fn plane() -> Arc<Plane> {
    Arc::new(Plane {
        primary: handle(1),
        overlay: handle(2),
        crtc: handle(3),
        props: Properties::new(
            handle(4),
            handle(5),
            handle(6),
            handle(7),
            handle(8),
            handle(9),
            handle(10),
            handle(11),
            handle(12),
            handle(13),
        ),
        active: AtomicBool::new(false),
        current_fb: Default::default(),
    })
}

fn show(plane: &Arc<Plane>) -> Flip {
    Flip::Show {
        plane: plane.clone(),
        primary: handle(14),
        panel: Placement {
            framebuffer: handle(15),
            x: 0,
            y: 0,
            width: 1920,
            height: 24,
        },
        frame: 36,
    }
}

#[cfg(not(feature = "experimental-sustained-panel"))]
#[test]
fn refused_attach_submits_the_original_primary_and_cursor() {
    let plane = plane();
    let mut original = AtomicModeReq::new();
    original.add_property(
        plane.primary,
        handle(4),
        property::Value::Framebuffer(Some(handle(16))),
    );
    original.add_property(
        handle::<plane::Handle>(22),
        handle(4),
        property::Value::Framebuffer(Some(handle(23))),
    );
    // drm-rs exposes the request for submission but has no property iterator.
    let unchanged = format!("{original:?}");
    let mut attached = original.clone();
    attached.add_property(
        plane.primary,
        handle(4),
        property::Value::Framebuffer(Some(handle(14))),
    );
    crate::add_cursor_plane_properties(
        &mut attached,
        plane.overlay,
        plane.crtc,
        plane.props,
        Some(Placement {
            framebuffer: handle(15),
            x: 0,
            y: 0,
            width: 1920,
            height: 24,
        }),
    );
    let attached = format!("{attached:?}");
    let mut attempts = 0;
    show(&plane)
        .commit(original, handle(4), |r| {
            attempts += 1;
            if attempts == 1 {
                assert_eq!(format!("{r:?}"), attached);
                Err(io::Error::other("driver refused the overlay"))
            } else {
                assert_eq!(format!("{r:?}"), unchanged);
                Ok(())
            }
        })
        .unwrap();
    assert_eq!(attempts, 2);
    assert!(!plane.active());
}

#[test]
fn failed_lock_or_fallback_replacement_keeps_the_plane_owned_until_retry() {
    let plane = plane();
    show(&plane)
        .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
        .unwrap();
    assert!(plane.active());
    let remove = Flip::Remove {
        plane: plane.clone(),
        frame: Some(37),
    };
    let mut lock = AtomicModeReq::new();
    lock.add_property(
        plane.primary,
        handle(4),
        property::Value::Framebuffer(Some(handle(30))),
    );
    let mut expected = lock.clone();
    expected.add_property(plane.overlay, handle(4), property::Value::Framebuffer(None));
    expected.add_property(plane.overlay, handle(5), property::Value::CRTC(None));
    let expected = format!("{expected:?}");
    assert!(
        remove
            .commit(lock.clone(), handle(4), |r| {
                assert_eq!(format!("{r:?}"), expected);
                Err::<(), _>(io::Error::from(io::ErrorKind::WouldBlock))
            })
            .is_err()
    );
    assert!(plane.active());
    remove
        .commit(lock, handle(4), |r| {
            assert_eq!(format!("{r:?}"), expected);
            Ok(())
        })
        .unwrap();
    assert!(!plane.active());
}

#[cfg(feature = "experimental-sustained-panel")]
#[test]
fn refused_panel_never_submits_the_black_primary_alone() {
    let plane = plane();
    let show = show(&plane);
    assert!(show.entry_test(&AtomicModeReq::new(), handle(4)).is_some());
    let mut attempts = 0;
    assert!(
        show.commit(AtomicModeReq::new(), handle(4), |_| {
            attempts += 1;
            Err::<(), _>(io::Error::from(io::ErrorKind::WouldBlock))
        })
        .is_err()
    );
    assert_eq!(attempts, 1);
    assert!(!plane.active());
    show.commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
        .unwrap();
    assert!(show.entry_test(&AtomicModeReq::new(), handle(4)).is_none());
    Flip::Remove {
        plane: plane.clone(),
        frame: Some(37),
    }
    .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
    .unwrap();
    assert!(show.entry_test(&AtomicModeReq::new(), handle(4)).is_some());
}

#[cfg(feature = "experimental-sustained-panel")]
#[test]
fn retiring_a_borrowed_primary_leaves_the_pool_framebuffer_owned() {
    use crate::{
        LibdrmNativePrimaryPlaneResourceBundle as Bundle,
        LibdrmNativePrimaryPlaneResourceCleanup as Cleanup,
    };
    let size = sophia_protocol::Size {
        width: 1920,
        height: 1080,
    };
    let mut bundle = Bundle::new(handle(71), None, size);
    let empty = Cleanup::from_imported_buffers([None; 4], size);
    assert_ne!(Cleanup::from_bundle(bundle), empty);
    bundle.borrowed = true;
    assert_eq!(Cleanup::from_bundle(bundle), empty);
}

#[test]
fn equal_plane_numbers_on_two_cards_do_not_share_retirement_or_refusal() {
    let left = plane();
    let right = plane();
    for (target, idle) in [(&left, &right), (&right, &left)] {
        let attach = show(target);
        attach
            .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
            .unwrap();
        assert!(target.active());
        assert!(!idle.active());

        show(idle)
            .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
            .unwrap();
        let remove = Flip::Remove {
            plane: target.clone(),
            frame: Some(37),
        };
        assert!(
            remove
                .commit(AtomicModeReq::new(), handle(4), |_| Err::<(), _>(
                    io::ErrorKind::WouldBlock.into()
                ))
                .is_err()
        );
        assert!(target.active());
        assert!(idle.active());
        remove
            .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
            .unwrap();
        assert!(!target.active());
        assert!(idle.active());
        Flip::Remove {
            plane: idle.clone(),
            frame: Some(38),
        }
        .commit(AtomicModeReq::new(), handle(4), |_| Ok(()))
        .unwrap();
    }
}
