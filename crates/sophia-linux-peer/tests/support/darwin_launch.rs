#![cfg(test)]

use super::*;

#[test]
fn possibly_truncated_list_stops_before_exec() {
    let mut command = Command::new("/usr/bin/true");
    let mut short = [MaybeUninit::uninit()];
    // SAFETY: exercise the same post-fork hook with room for just one
    // descriptor. It must stop before using any entry of the short list.
    unsafe {
        command.pre_exec(move || mark(&mut short, 0));
    }
    let error = command.spawn().unwrap_err();
    assert_eq!(error.raw_os_error(), Some(libc::EIO));
}
