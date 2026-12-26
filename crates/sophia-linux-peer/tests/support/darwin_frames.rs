use sophia_linux_peer::{
    DarwinProcess, FRAME_BYTES, FrameInbox, duplicate_inherited_fd, publish_snapshot,
};
use std::{
    io::{ErrorKind, Read, Write},
    os::unix::net::UnixStream,
    ptr,
    time::{Duration, Instant},
};
const WAIT: Duration = Duration::from_secs(5);

unsafe extern "C" {
    static mach_task_self_: libc::mach_port_t;
    fn mach_port_names(
        task: libc::mach_port_t,
        names: *mut *mut u32,
        count: *mut u32,
        types: *mut *mut u32,
        type_count: *mut u32,
    ) -> i32;
}

// Sample a single-threaded test with both children blocked. Each received
// memory entry must introduce a name, then leave the original set intact.
fn names() -> Vec<u32> {
    let (mut ports, mut types) = (ptr::null_mut(), ptr::null_mut());
    let (mut count, mut type_count) = (0, 0);
    // SAFETY: the kernel supplies two arrays of the reported lengths. Both
    // mappings belong to this task and are released after copying the names.
    unsafe {
        assert_eq!(
            mach_port_names(
                mach_task_self_,
                &mut ports,
                &mut count,
                &mut types,
                &mut type_count
            ),
            0
        );
        assert!(count > 0 && count == type_count);
        let mut result = std::slice::from_raw_parts(ports, count as usize).to_vec();
        for address in [ports, types] {
            assert_eq!(
                libc::vm_deallocate(
                    mach_task_self_,
                    address as _,
                    (count as usize * size_of::<u32>()) as _
                ),
                0
            );
        }
        result.sort_unstable();
        result
    }
}

fn child() {
    let mut control = UnixStream::from(duplicate_inherited_fd(3).unwrap());
    control.set_read_timeout(Some(WAIT)).unwrap();
    let pixels = vec![0x57; FRAME_BYTES];
    assert!(publish_snapshot(1, &pixels[1..]).is_err());
    loop {
        let mut byte = [0];
        control.read_exact(&mut byte).unwrap();
        if byte[0] == 0 {
            return;
        }
        publish_snapshot(i32::from(byte[0]), &pixels).unwrap();
        control.write_all(&byte).unwrap();
    }
}

fn spawn(inbox: &FrameInbox) -> (DarwinProcess, UnixStream) {
    let (parent, peer) = UnixStream::pair().unwrap();
    parent.set_read_timeout(Some(WAIT)).unwrap();
    let process = DarwinProcess::spawn_with_inbox("unused", "frames", peer, Some(inbox)).unwrap();
    (process, parent)
}

fn finish(mut process: DarwinProcess, mut wire: UnixStream) {
    wire.write_all(&[0]).unwrap();
    let end = Instant::now() + WAIT;
    loop {
        if let Some(status) = process.try_wait().unwrap() {
            assert!(status.success());
            return;
        }
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn run() {
    if std::env::args().nth(1).as_deref() == Some("--child") {
        return child();
    }
    let inbox = FrameInbox::new().unwrap();
    let (mut producer, mut wire) = spawn(&inbox);
    let (mut other, other_wire) = spawn(&inbox);
    let (pin, _exit) = producer.watch().unwrap();
    let (foreign, _other_exit) = other.watch().unwrap();
    assert!(inbox.receive(&pin, 1).is_err());
    let before = names();
    for sequence in 1..=5 {
        wire.write_all(&[sequence]).unwrap();
        let mut ready = [0];
        wire.read_exact(&mut ready).unwrap();
        assert_eq!(ready, [sequence]);
        let seq = i32::from(sequence);
        match sequence {
            1 => assert!(
                matches!(inbox.receive(&foreign,seq),Err(e) if e.kind()==ErrorKind::PermissionDenied)
            ),
            2 => assert!(
                matches!(inbox.receive(&pin,seq-1),Err(e) if e.kind()==ErrorKind::InvalidData)
            ),
            _ => {
                let offer = inbox.receive(&pin, seq).unwrap();
                assert_eq!(names().len(), before.len() + 1);
                let mut copy = vec![0; FRAME_BYTES];
                match sequence {
                    3 => drop(offer),
                    4 => assert!(offer.copy_into(&mut copy[1..]).is_err()),
                    _ => {
                        offer.copy_into(&mut copy).unwrap();
                        assert!(copy.iter().all(|&byte| byte == 0x57));
                    }
                }
            }
        }
        assert_eq!(names(), before);
        pin.check_live().unwrap();
        foreign.check_live().unwrap();
    }
    finish(producer, wire);
    finish(other, other_wire);
}
