//! Pixel memory made by its reader, with a writer that cooperates. This shows
//! function only and proves no guarantee of the host.
use sophia_linux_peer::{MAX_PIXEL_SOURCE, PixelSource};

#[cfg(not(target_os = "linux"))]
#[test]
fn a_host_without_a_source_refuses() {
    let refused = PixelSource::create(4096).err().unwrap();
    assert_eq!(refused.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn lengths_that_are_no_source_are_refused() {
    for length in [0, 1, 4095, 4097, MAX_PIXEL_SOURCE + 4096] {
        assert!(PixelSource::create(length).is_err(), "{length}");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::fd::{AsFd, AsRawFd, OwnedFd};

    const LENGTH: usize = 2 * 8192;

    /// The client's end: one writable mapping, and its handle closed.
    struct Writer(*mut u8);
    impl Writer {
        fn map(handle: OwnedFd) -> std::io::Result<Self> {
            // SAFETY: a new shared mapping at an address the kernel chooses.
            let address = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    LENGTH,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    handle.as_raw_fd(),
                    0,
                )
            };
            if address == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Self(address.cast()))
        }
        fn write(&self, offset: usize, bytes: &[u8]) {
            assert!(offset + bytes.len() <= LENGTH);
            // SAFETY: inside this live mapping, and nobody reads meanwhile.
            unsafe { self.0.add(offset).copy_from(bytes.as_ptr(), bytes.len()) }
        }
    }
    impl Drop for Writer {
        fn drop(&mut self) {
            // SAFETY: the mapping made in `map`.
            unsafe { libc::munmap(self.0.cast(), LENGTH) };
        }
    }

    fn client(source: &PixelSource) -> Writer {
        Writer::map(source.handle().try_clone_to_owned().unwrap()).unwrap()
    }

    #[test]
    fn what_the_client_writes_before_and_after_is_what_session_reads() {
        let source = PixelSource::create(LENGTH).unwrap();
        let writer = client(&source);
        writer.write(4096, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        let view = source.secure().unwrap();
        assert_eq!(view.length(), LENGTH);
        assert_eq!(view.generation(0), Some(0));

        let mut pixels = [0xee; 12];
        assert!(view.copy(4096, &mut pixels));
        assert_eq!(pixels, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);

        writer.write(8192, &0x0102_0304_0506_0708_u64.to_le_bytes());
        writer.write(LENGTH - 4, &[9; 4]);
        assert_eq!(view.generation(8192), Some(0x0102_0304_0506_0708));
        let mut last = [0; 4096];
        assert!(view.copy(LENGTH - 4096, &mut last));
        assert_eq!((last[4091], last[4092], last[4095]), (0, 9, 9));

        drop(writer);
        assert_eq!(view.generation(8192), Some(0x0102_0304_0506_0708));
    }

    #[test]
    fn reads_outside_the_source_or_off_the_words_copy_nothing() {
        let source = PixelSource::create(LENGTH).unwrap();
        let _writer = client(&source);
        let view = source.secure().unwrap();
        assert_eq!(view.generation(LENGTH), None);
        assert_eq!(view.generation(4), None);
        assert_eq!(view.generation(usize::MAX - 7), None);
        for (offset, length) in [
            (LENGTH, 4),
            (LENGTH - 8, 12),
            (4, 4),
            (0, 3),
            (usize::MAX - 7, 8),
        ] {
            let mut to = vec![0xee; length];
            assert!(!view.copy(offset, &mut to), "{offset} {length}");
            assert!(to.iter().all(|byte| *byte == 0xee));
        }
    }

    #[test]
    fn a_secured_source_keeps_its_length_and_gives_no_new_writable_mapping() {
        let source = PixelSource::create(LENGTH).unwrap();
        let kept = source.handle().try_clone_to_owned().unwrap();
        let _writer = client(&source);
        let view = source.secure().unwrap();
        for length in [0, LENGTH as libc::off_t + 4096] {
            // SAFETY: a live descriptor; the kernel is to refuse the call.
            assert_eq!(
                unsafe { libc::ftruncate(kept.as_fd().as_raw_fd(), length) },
                -1
            );
        }
        assert!(Writer::map(kept).is_err());
        assert_eq!(view.generation(LENGTH - 8), Some(0));
    }

    #[test]
    fn a_view_gives_its_source_back_to_be_secured_again() {
        let source = PixelSource::create(LENGTH).unwrap();
        let kept = source.handle().try_clone_to_owned().unwrap();
        let writer = client(&source);
        let source = source.secure().unwrap().into_source();
        writer.write(8192, &7_u64.to_le_bytes());
        let view = source.secure().unwrap();
        assert_eq!(view.generation(8192), Some(7), "the client's old mapping");
        writer.write(8192, &8_u64.to_le_bytes());
        assert_eq!(view.generation(8192), Some(8));
        assert!(Writer::map(kept).is_err());
    }

    #[test]
    fn a_source_that_cannot_be_protected_is_not_mapped() {
        let source = PixelSource::create(LENGTH).unwrap();
        // SAFETY: a live descriptor and a valid seal bit.
        let sealed = unsafe {
            libc::fcntl(
                source.handle().as_raw_fd(),
                libc::F_ADD_SEALS,
                libc::F_SEAL_SEAL,
            )
        };
        assert_eq!(sealed, 0);
        assert!(source.secure().is_err());
    }
}
