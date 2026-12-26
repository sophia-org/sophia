#![cfg(not(any(target_os = "linux", target_os = "freebsd")))]

use sophia_sysv_shm::{
    AccessError, ClientFile, ClientMapping, DescriptorMapping, MAX_SEGMENT_BYTES,
};
use std::os::fd::AsFd;

#[test]
fn no_segment_or_client_descriptor_can_be_attached() {
    const { assert!(!sophia_sysv_shm::ATTACH_TESTED) };
    for size in [0, MAX_SEGMENT_BYTES + 1] {
        assert_eq!(
            DescriptorMapping::create_sealed(size).err(),
            Some(AccessError::TooLarge)
        );
    }
    for size in [1, 4096, MAX_SEGMENT_BYTES] {
        assert_eq!(
            DescriptorMapping::create_sealed(size).err(),
            Some(AccessError::MapFailed)
        );
    }
    for read_only in [true, false] {
        let file = std::fs::File::open("/dev/null").unwrap();
        assert_eq!(
            DescriptorMapping::map(file.as_fd(), read_only).err(),
            Some(AccessError::MapFailed)
        );
        assert_eq!(
            ClientFile::attach(file.into(), read_only).err(),
            Some(AccessError::FileRefused)
        );
    }
    assert_eq!(
        ClientMapping::attach_sysv(0).err(),
        Some(AccessError::AttachFailed)
    );
    assert_eq!(
        sophia_sysv_shm::write_bytes(0, 0, &[1]),
        Err(AccessError::AttachFailed)
    );
}
