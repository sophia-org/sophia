use super::*;
use sophia_shared_memory::{MAX_READ_BYTES, RingReader};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::sync::Arc;

const SIZE: i32 = libc::F_SEAL_GROW | libc::F_SEAL_SHRINK;
#[allow(unsafe_code)]
fn source(len: usize, seals: i32, cloexec: bool) -> File {
    let flags = libc::MFD_ALLOW_SEALING | if cloexec { libc::MFD_CLOEXEC } else { 0 };
    // SAFETY: the name is terminated and a successful descriptor has one owner.
    let raw = unsafe { libc::memfd_create(c"source-test".as_ptr(), flags) };
    assert!(raw >= 0);
    // SAFETY: memfd_create returned a new descriptor and this is its only owner.
    let f = unsafe { File::from_raw_fd(raw) };
    f.set_len(len as u64).unwrap();
    // SAFETY: F_ADD_SEALS takes an integer on this live test file.
    assert_eq!(unsafe { libc::fcntl(raw, libc::F_ADD_SEALS, seals) }, 0);
    f
}

#[test]
fn setup_preserves_r10_and_refuses_wrong_sources() {
    let layout = SourceLayout::new(ShellR10, 1, 4, 4).unwrap();
    let n = layout.source_bytes();
    for seals in [0, libc::F_SEAL_GROW, libc::F_SEAL_SHRINK] {
        assert!(matches!(
            SourceReader::import_r10(source(n + 1, seals, true).into(), layout),
            Err(SourceError::BadSeals)
        ));
    }
    for wrong in [n - 1, n + 1] {
        assert!(matches!(
            SourceReader::import_r10(source(wrong, SIZE, true).into(), layout),
            Err(SourceError::WrongLength)
        ));
    }
    assert!(matches!(
        SourceReader::import_r10(source(n, SIZE, false).into(), layout),
        Err(SourceError::Invalid)
    ));
    let f = source(n, SIZE, true);
    let wo = OpenOptions::new()
        .write(true)
        .open(format!("/proc/self/fd/{}", f.as_raw_fd()))
        .unwrap();
    assert!(matches!(
        SourceReader::import_r10(wo.into(), layout),
        Err(SourceError::Invalid)
    ));
    assert!(
        RingReader::import(f.try_clone().unwrap().into(), Layout::new(1, 4).unwrap(), 1).is_err()
    );
    let reader = SourceReader::import_r10(f.into(), layout).unwrap();
    assert_eq!(reader.layout(), layout);
    let sealed = source(
        n,
        SIZE | libc::F_SEAL_FUTURE_WRITE | libc::F_SEAL_SEAL,
        true,
    );
    let ro = File::open(format!("/proc/self/fd/{}", sealed.as_raw_fd())).unwrap();
    drop(sealed);
    let reader = SourceReader::import_r10(ro.into(), layout).unwrap();
    let mut byte = [1];
    reader.read_at((n - 1) as u64, &mut byte).unwrap();
    assert_eq!(byte, [0]);
    for role in [Shell, Application] {
        let v1 = SourceLayout::new(role, 2, 4, 4).unwrap();
        let fd: OwnedFd = source(v1.source_bytes(), SIZE, true).into();
        assert!(matches!(
            SourceReader::import_r10(fd, v1),
            Err(SourceError::Invalid)
        ));
    }
}

#[test]
fn header_and_bounded_units_go_directly_to_a_workers_reservation() {
    let layout = SourceLayout::new(ShellR10, 2, MAX_BYTES, MAX_BYTES).unwrap();
    let f = source(layout.source_bytes(), SIZE, true);
    let at = layout.slot_offset(1).unwrap();
    f.write_all_at(&42u64.to_le_bytes(), at).unwrap();
    let start = at + 4096;
    let unit = MAX_READ_BYTES;
    f.write_all_at(&vec![7; unit], start).unwrap();
    f.write_all_at(&[9], start + unit as u64).unwrap();
    let last = layout.source_bytes() as u64 - 1;
    f.write_all_at(&[11], last).unwrap();
    let reader = Arc::new(SourceReader::import_r10(f.into(), layout).unwrap());
    let mut buf = vec![0; 2 * unit];
    let mut header = [0; 8];
    reader.read_at(at, &mut header).unwrap();
    assert_eq!(u64::from_le_bytes(header), 42);
    let worker = reader.clone();
    drop(reader);
    std::thread::scope(|s| {
        s.spawn(move || {
            for (i, dst) in buf.chunks_mut(unit).enumerate() {
                if i == 1 {
                    // Owner cancels at the first boundary.
                    break;
                }
                worker.read_at(start, dst).unwrap();
            }
            assert!(buf[..unit].iter().all(|b| *b == 7));
            assert!(buf[unit..].iter().all(|b| *b == 0));
            worker.read_at(last, &mut buf[..1]).unwrap();
            assert_eq!(buf[0], 11);
            assert!(matches!(
                worker.read_at(last, &mut buf[..2]),
                Err(SourceError::Invalid)
            ));
        });
    });
}
