use std::os::fd::OwnedFd;

pub fn open() -> Option<(OwnedFd, OwnedFd)> {
    let result = sophia_linux_peer::wake_pair();
    // Older Darwin releases must refuse. An unexpected refusal on a
    // system that exports pipe2 must still fail the test.
    #[cfg(target_os = "macos")]
    {
        // SAFETY: only test availability of the NUL-terminated symbol.
        if unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"pipe2".as_ptr()) }.is_null() {
            assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::Unsupported);
            return None;
        }
    }
    Some(result.unwrap())
}
