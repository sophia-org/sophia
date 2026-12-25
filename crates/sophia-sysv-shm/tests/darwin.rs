#![cfg(target_os = "macos")]

use sophia_sysv_shm::{AccessError, DescriptorMapping, MAX_SEGMENT_BYTES};

#[test]
fn segment_creation_keeps_bounds_and_refuses_unsealed_storage() {
    for size in [0, MAX_SEGMENT_BYTES + 1] {
        assert_eq!(
            DescriptorMapping::create_sealed(size).err(),
            Some(AccessError::TooLarge)
        );
    }
    assert_eq!(
        DescriptorMapping::create_sealed(4096).err(),
        Some(AccessError::MapFailed)
    );
}
