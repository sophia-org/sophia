#![cfg(any(target_os = "linux", target_os = "freebsd"))]

use rustix::fs::{MemfdFlags, OFlags, SealFlags, fcntl_add_seals, ftruncate, memfd_create};
use sophia_sysv_shm::{AccessError, ClientFile, DescriptorMapping};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::FileExt;

fn file(len: u64) -> std::fs::File {
    let file = std::fs::File::from(memfd_create("client", MemfdFlags::ALLOW_SEALING).unwrap());
    file.set_len(len).unwrap();
    file
}

fn attach(file: &std::fs::File, read_only: bool) -> Result<ClientFile, AccessError> {
    ClientFile::attach(file.try_clone().unwrap().into(), read_only)
}

#[test]
fn rows_are_packed_whether_or_not_they_fill_the_width() {
    let source = file(64);
    let bytes: Vec<u8> = (0..64).collect();
    source.write_all_at(&bytes, 0).unwrap();
    let client = attach(&source, true).unwrap();
    assert_eq!(client.copy_rows(16, 16, 0, 16, 3).unwrap(), &bytes[16..64]);
    assert_eq!(
        client.copy_rows(16, 16, 4, 8, 3).unwrap(),
        [&bytes[20..28], &bytes[36..44], &bytes[52..60]].concat()
    );
    assert_eq!(
        client.copy_rows(16, 16, 4, 8, 4),
        Err(AccessError::OutOfBounds)
    );
    assert_eq!(
        client.copy_rows(0, 16, 12, 8, 1),
        Err(AccessError::OutOfBounds)
    );
}

#[test]
fn a_file_cut_short_refuses_reads_and_writes_and_stays_short() {
    let source = file(4096);
    let client = attach(&source, false).unwrap();
    client.write_bytes(4000, &[7; 96]).unwrap();
    assert_eq!(client.copy_bytes(4000, 96).unwrap(), [7; 96]);
    ftruncate(&source, 100).unwrap();
    assert_eq!(client.copy_bytes(50, 100), Err(AccessError::FileRefused));
    assert_eq!(
        client.copy_rows(0, 64, 0, 64, 4),
        Err(AccessError::FileRefused)
    );
    assert_eq!(
        client.write_bytes(50, &[1; 100]),
        Err(AccessError::FileRefused)
    );
    assert_eq!(source.metadata().unwrap().len(), 100);
    assert_eq!(client.copy_bytes(0, 100).unwrap().len(), 100);
}

#[test]
fn attaching_needs_the_access_the_client_declared() {
    let source = file(64);
    let reopened = |flags| {
        let path = format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&source));
        rustix::fs::open(path, flags, rustix::fs::Mode::empty()).unwrap()
    };
    let read = |flags, read_only| ClientFile::attach(reopened(flags), read_only).map(drop);
    assert_eq!(read(OFlags::RDONLY, true), Ok(()));
    assert_eq!(read(OFlags::RDONLY, false), Err(AccessError::MapFailed));
    assert_eq!(read(OFlags::WRONLY, true), Err(AccessError::MapFailed));
    assert_eq!(read(OFlags::PATH, true), Err(AccessError::MapFailed));
    assert_eq!(
        attach(&source, true).unwrap().write_bytes(0, &[1]),
        Err(AccessError::ReadOnlySegment)
    );
    assert!(attach(&file(0), true).is_err());
}

#[test]
fn only_a_file_that_cannot_shrink_is_mapped() {
    let source = file(64);
    assert!(attach(&source, true).unwrap().sealable());
    assert_eq!(
        DescriptorMapping::map(source.as_fd(), true).err(),
        Some(AccessError::MapFailed)
    );
    fcntl_add_seals(&source, SealFlags::SHRINK | SealFlags::SEAL).unwrap();
    assert!(attach(&source, true).unwrap().sealable());
    assert!(DescriptorMapping::map(source.as_fd(), true).is_ok());
    let plain: OwnedFd = memfd_create("plain", MemfdFlags::empty()).unwrap();
    ftruncate(&plain, 64).unwrap();
    assert!(!ClientFile::attach(plain, true).unwrap().sealable());
}
