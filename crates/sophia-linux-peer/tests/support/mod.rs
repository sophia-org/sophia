/// Count this process's descriptors without `/proc` or a mounted fdescfs.
pub fn open_descriptors() -> usize {
    // SAFETY: F_GETFD only queries a number; the kernel validates it.
    (0..4096)
        .filter(|&fd| unsafe { libc::fcntl(fd, libc::F_GETFD) } >= 0)
        .count()
}
