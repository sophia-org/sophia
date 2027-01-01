#![cfg(test)]

use super::*;
use crate::{
    LibdrmNativePlaneFormatSnapshot as Snapshot, LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
    LibdrmNativePrimaryPlaneFramebufferCreateDetail as Created, LibdrmNativePrimaryPlaneSelection,
    create_native_primary_plane_resources_from_dma_bufs,
    drm::framebuffer_test_device::{DCC, Device, SIZE, descriptor},
};
use DonorFrameRefusal as Refusal;
use sophia_protocol::DRM_FORMAT_ARGB8888;

/// IN_FORMATS with XRGB8888 in bit 0 and ARGB8888 in bit 1 of each row.
fn plane(layouts: &[(u64, u64)]) -> Snapshot {
    let mut blob = vec![0; 32 + layouts.len() * 24];
    for (offset, value) in [
        (0, 1),
        (8, 2),
        (12, 24),
        (16, layouts.len() as u32),
        (20, 32),
        (24, DRM_FORMAT_XRGB8888),
        (28, DRM_FORMAT_ARGB8888),
    ] {
        blob[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
    }
    for (index, (formats, modifier)) in layouts.iter().enumerate() {
        let row = 32 + index * 24;
        blob[row..row + 8].copy_from_slice(&formats.to_ne_bytes());
        blob[row + 16..row + 24].copy_from_slice(&modifier.to_ne_bytes());
    }
    Snapshot::parse(13, 77, &blob)
}

#[test]
fn a_plan_asks_for_linear_even_where_the_plane_prefers_another_layout() {
    for layouts in [vec![(1, LINEAR)], vec![(3, DCC), (3, LINEAR)]] {
        let plan = DonorFramePlan::new(SIZE, &plane(&layouts), None).unwrap();
        assert_eq!(plan.modifiers(), [LINEAR]);
    }
}

#[test]
fn a_plane_without_linear_xrgb_has_no_plan() {
    // Tiled only, and linear for the other format only.
    for layouts in [vec![(3, DCC)], vec![(2, LINEAR), (1, DCC)], vec![]] {
        for modifiers in [None, Some(false), Some(true)] {
            assert_eq!(
                DonorFramePlan::new(SIZE, &plane(&layouts), modifiers),
                Err(Refusal::LinearUnsupported)
            );
        }
    }
}

#[test]
fn a_missing_list_is_linear_only_on_a_card_known_to_have_no_modifiers() {
    let absent = Snapshot::unavailable(13, Unknown::Unavailable);
    assert!(DonorFramePlan::new(SIZE, &absent, Some(false)).is_ok());
    for modifiers in [None, Some(true)] {
        assert_eq!(
            DonorFramePlan::new(SIZE, &absent, modifiers),
            Err(Refusal::LayoutUnknown)
        );
    }
    for reason in [Unknown::ReadFailed, Unknown::Malformed] {
        let unread = Snapshot::unavailable(13, reason);
        assert_eq!(
            DonorFramePlan::new(SIZE, &unread, Some(false)),
            Err(Refusal::LayoutUnknown)
        );
    }
}

#[test]
fn only_the_planned_linear_frame_is_admitted() {
    let plan = DonorFramePlan::new(SIZE, &plane(&[(1, LINEAR)]), None).unwrap();
    let good = descriptor(LINEAR);
    assert_eq!(plan.admit(&good), Ok(()));
    let frame = |size, format, pitch, modifier| {
        LiveRendererScanoutBufferDescriptor::for_imported_dma_buf_planes(
            size,
            format,
            1,
            [pitch, 0, 0, 0],
            [0; 4],
            modifier,
        )
    };
    let half = Size {
        width: 960,
        height: 540,
    };
    for (refused, reason) in [
        (descriptor(DCC), Refusal::NotLinear),
        // What the renderer's own fallback returns.
        (frame(SIZE, good.format, 7680, None), Refusal::NotLinear),
        (
            frame(half, good.format, 3840, Some(LINEAR)),
            Refusal::SizeMismatch,
        ),
        (
            frame(SIZE, DRM_FORMAT_ARGB8888, 7680, Some(LINEAR)),
            Refusal::FormatMismatch,
        ),
        (
            frame(SIZE, good.format, 7676, Some(LINEAR)),
            Refusal::InvalidFrame,
        ),
    ] {
        assert_eq!(plan.admit(&refused), Err(reason), "{refused:?}");
    }
    for size in [(0, 1080), (1920, 0), (-1, 1080)] {
        let size = Size {
            width: size.0,
            height: size.1,
        };
        assert_eq!(
            DonorFramePlan::new(size, &plane(&[(1, LINEAR)]), None),
            Err(Refusal::InvalidSize)
        );
    }
}

/// The display card imports the donor's file, and never sees a donor handle.
#[test]
fn an_admitted_frame_takes_the_existing_import_path_on_the_display_card() {
    let selection = LibdrmNativePrimaryPlaneSelection::new(
        ::drm::control::from_u32(11).unwrap(),
        ::drm::control::from_u32(12).unwrap(),
        ::drm::control::from_u32(13).unwrap(),
        SIZE,
        None,
    );
    let frame = descriptor(LINEAR);
    for (modifiers, call, detail) in [
        (None, "explicit", Created::CreatedWithAddFb2Modifiers),
        (Some(false), "implicit", Created::CreatedWithAddFb2),
    ] {
        let card = Device::new();
        card.modifiers_supported.set(modifiers);
        card.framebuffer_calls.replace(Some(Vec::new()));
        DonorFramePlan::new(SIZE, &plane(&[(1, LINEAR)]), modifiers)
            .unwrap()
            .admit(&frame)
            .unwrap();
        let file = std::fs::File::open("/dev/null").unwrap();
        let created = create_native_primary_plane_resources_from_dma_bufs(
            &card,
            selection,
            frame,
            [Some(file.into()), None, None, None],
        );
        assert_eq!(created.framebuffer, Some(detail));
        assert!(created.resources.is_some());
        assert_eq!(card.imports.get(), 1);
        assert_eq!(*card.framebuffer_calls.borrow(), Some(vec![call]));
    }
    // A card that cannot import it has no framebuffer, and nothing is left.
    let card = Device::new();
    card.import_failure.set(Some(1));
    let file = std::fs::File::open("/dev/null").unwrap();
    let refused = create_native_primary_plane_resources_from_dma_bufs(
        &card,
        selection,
        frame,
        [Some(file.into()), None, None, None],
    );
    assert!(refused.resources.is_none() && refused.cleanup.is_none());
    assert_eq!(card.addfb_calls.get(), 0);
}
