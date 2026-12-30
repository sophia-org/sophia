#![cfg(all(target_os = "linux", feature = "experimental-panel-pull"))]
use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
use sophia_isb::PullSource;
use std::{
    fs::File,
    os::{fd::AsRawFd, unix::fs::FileExt},
};

const SIZE: u64 = PullSource::BYTES as u64;
fn fixed() -> SealFlags {
    SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL
}
fn source(size: u64, seals: SealFlags) -> File {
    let file = File::from(memfd_create("panel", MemfdFlags::ALLOW_SEALING).unwrap());
    file.set_len(size).unwrap();
    fcntl_add_seals(&file, seals).unwrap();
    file
}

#[test]
fn writes_match_the_launch_file_without_prefix_or_padding() {
    let f = source(SIZE, fixed());
    let mut mapping = PullSource::inherited(f.as_raw_fd()).unwrap();
    for frame in [1u8, 2] {
        mapping.paint(|i| [i as u8, (i >> 8) as u8, frame, 255]);
        let mut bytes = vec![0; SIZE as usize];
        f.read_exact_at(&mut bytes, 0).unwrap();
        for (i, p) in bytes.chunks_exact(4).enumerate() {
            assert_eq!(p, [i as u8, (i >> 8) as u8, frame, 255]);
        }
    }
}

#[test]
fn refuses_wrong_launch_source() {
    for fd in [-1, 0, 1, 2, i32::MAX] {
        assert!(PullSource::inherited(fd).is_err());
    }
    for (size, seals) in [
        (SIZE - 1, fixed()),
        (SIZE + 1, fixed()),
        (SIZE, fixed() - SealFlags::SEAL),
        (SIZE, fixed() - SealFlags::GROW),
        (SIZE, fixed() - SealFlags::SHRINK),
        (SIZE, fixed() | SealFlags::WRITE),
        (SIZE, fixed() | SealFlags::FUTURE_WRITE),
    ] {
        let f = source(size, seals);
        assert!(PullSource::inherited(f.as_raw_fd()).is_err());
    }
    let f = source(SIZE, fixed());
    let ro = File::open(format!("/proc/self/fd/{}", f.as_raw_fd())).unwrap();
    assert!(PullSource::inherited(ro.as_raw_fd()).is_err());
    let other = File::open("/dev/null").unwrap();
    assert!(PullSource::inherited(other.as_raw_fd()).is_err());
}
