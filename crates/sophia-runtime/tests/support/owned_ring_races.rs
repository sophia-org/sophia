//! Deterministic interruption of the real pread adapter at worker checkpoints.
use crate::*;
use std::cell::Cell;
use std::os::unix::fs::FileExt;

#[test]
fn owned_ring_changed_after_payload_read_is_rejected_without_retry() {
    let geometry = OwnedRingGeometry::new(1, 8).unwrap();
    let file = std::fs::File::from(
        rustix::fs::memfd_create(
            "ring-race",
            rustix::fs::MemfdFlags::CLOEXEC | rustix::fs::MemfdFlags::ALLOW_SEALING,
        )
        .unwrap(),
    );
    file.set_len(geometry.source_bytes() as u64).unwrap();
    rustix::fs::fcntl_add_seals(
        &file,
        rustix::fs::SealFlags::GROW | rustix::fs::SealFlags::SHRINK,
    )
    .unwrap();
    file.write_all_at(&2_u64.to_le_bytes(), 0).unwrap();
    let mut ring = OwnedRing::admit(file.try_clone().unwrap(), reserved(geometry)).unwrap();
    let identity = OwnedSlotIdentity {
        offer: 1,
        slot: 0,
        generation: 2,
    };
    let checks = Cell::new(0);
    let result = ring.offer(identity, 8).unwrap().copy(|| {
        checks.set(checks.get() + 1);
        if checks.get() == 4 {
            file.write_all_at(&4_u64.to_le_bytes(), 0).unwrap();
        }
        Ok(())
    });
    assert_eq!(result.err(), Some(IsbValidationFailure::GenerationChanged));
    assert_eq!(checks.get(), 4, "no recopy or post-failure progress");
    assert_eq!(ring.pending_release(0), Some(identity));
}

#[test]
fn owned_ring_cancellation_between_reads_releases_only_the_source_ticket() {
    let geometry = OwnedRingGeometry::new(1, 8).unwrap();
    let file = std::fs::File::from(
        rustix::fs::memfd_create(
            "ring-cancel",
            rustix::fs::MemfdFlags::CLOEXEC | rustix::fs::MemfdFlags::ALLOW_SEALING,
        )
        .unwrap(),
    );
    file.set_len(geometry.source_bytes() as u64).unwrap();
    rustix::fs::fcntl_add_seals(
        &file,
        rustix::fs::SealFlags::GROW | rustix::fs::SealFlags::SHRINK,
    )
    .unwrap();
    file.write_all_at(&2_u64.to_le_bytes(), 0).unwrap();
    let mut ring = OwnedRing::admit(file, reserved(geometry)).unwrap();
    let identity = OwnedSlotIdentity {
        offer: 1,
        slot: 0,
        generation: 2,
    };
    let checks = Cell::new(0);
    let result = ring.offer(identity, 8).unwrap().copy(|| {
        checks.set(checks.get() + 1);
        if checks.get() == 3 {
            Err(IsbValidationFailure::Cancelled)
        } else {
            Ok(())
        }
    });
    assert_eq!(result.err(), Some(IsbValidationFailure::Cancelled));
    assert_eq!(checks.get(), 3);
    assert_eq!(
        ring.outstanding(),
        1,
        "read ending does not consume journal obligation"
    );
    assert_eq!(ring.pending_release(0), Some(identity));
    assert!(ring.confirm_release(identity));
}

#[test]
fn a_copy_of_several_units_is_exact_and_stops_between_them() {
    const PIXELS: usize = (5 << 20) / 2;
    let geometry = OwnedRingGeometry::new(2, 3 << 20).unwrap();
    let file = std::fs::File::from(
        rustix::fs::memfd_create(
            "ring-units",
            rustix::fs::MemfdFlags::CLOEXEC | rustix::fs::MemfdFlags::ALLOW_SEALING,
        )
        .unwrap(),
    );
    file.set_len(geometry.source_bytes() as u64).unwrap();
    rustix::fs::fcntl_add_seals(
        &file,
        rustix::fs::SealFlags::GROW | rustix::fs::SealFlags::SHRINK,
    )
    .unwrap();
    let slot = geometry.slot_extent() as u64;
    let image: Vec<u8> = (0..PIXELS / 4)
        .flat_map(|pixel| (pixel as u32).to_le_bytes())
        .collect();
    file.write_all_at(&image, slot + 4096).unwrap();
    let mut ring = OwnedRing::admit(file.try_clone().unwrap(), reserved(geometry)).unwrap();
    // Two checks before the units, one before each of three, two after them.
    for (offer, stop_at, checked) in [(1, None, 7), (2, Some(5), 5)] {
        let identity = OwnedSlotIdentity {
            offer,
            slot: 1,
            generation: offer * 2,
        };
        file.write_all_at(&identity.generation.to_le_bytes(), slot)
            .unwrap();
        let checks = Cell::new(0);
        let result = ring.offer(identity, PIXELS).unwrap().copy(|| {
            checks.set(checks.get() + 1);
            if stop_at == Some(checks.get()) {
                return Err(IsbValidationFailure::Cancelled);
            }
            Ok(())
        });
        match stop_at {
            None => assert!(result.unwrap()[..] == image[..], "another image was copied"),
            Some(_) => assert_eq!(result.err(), Some(IsbValidationFailure::Cancelled)),
        }
        assert_eq!(checks.get(), checked);
        assert!(ring.confirm_release(identity));
    }
}

fn reserved(geometry: OwnedRingGeometry) -> OwnedRingSourceReservation {
    let grant = sophia_protocol::ContentGrant {
        connection_epoch: 1,
        content_grant_epoch: 1,
    };
    let mut registry = ContentEpochRegistry::new(64 << 20).unwrap();
    registry
        .admit(sophia_protocol::ContentLimits::prototype(grant))
        .unwrap();
    registry.reserve_owned_ring_source(grant, geometry).unwrap()
}
