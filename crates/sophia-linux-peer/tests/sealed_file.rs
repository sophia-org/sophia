use sophia_linux_peer::sealed_file;

#[cfg(target_os = "linux")]
#[test]
fn a_sealed_file_has_its_bytes_and_takes_no_others() {
    use sophia_linux_peer::SealedMapping;
    use std::io::Write;
    use std::os::fd::AsRawFd;
    let bytes: Vec<u8> = (0..10_000_u32).map(|n| (n % 251) as u8).collect();
    let file = sealed_file(&bytes).unwrap();
    let mut maker = std::fs::File::from(file.try_clone().unwrap());
    assert!(maker.write_all(b"x").is_err());
    assert!(maker.set_len(1).is_err());
    assert!(maker.set_len(20_000).is_err());
    // SAFETY: the kernel chooses the address, and nothing uses a mapping.
    let writable = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            bytes.len(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        )
    };
    assert_eq!(writable, libc::MAP_FAILED);
    let mapping = SealedMapping::map(file, bytes.len()).unwrap();
    assert_eq!(mapping.bytes(), bytes);
    assert!(sealed_file(&[]).is_err());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn another_host_refuses() {
    let error = sealed_file(b"x").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
}
