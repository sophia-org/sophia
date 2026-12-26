#![cfg(target_os = "macos")]

use sophia_wake::{Wake, channel};
use std::io::ErrorKind;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn wake_and_channel_require_the_same_atomic_pipe_as_the_listener() {
    match sophia_linux_peer::wake_pair() {
        Err(error) => {
            assert_eq!(error.kind(), ErrorKind::Unsupported);
            assert_eq!(Wake::new().unwrap_err().kind(), ErrorKind::Unsupported);
            assert_eq!(
                channel::bounded::<u8>(1).err().unwrap().kind(),
                ErrorKind::Unsupported
            );
        }
        Ok(_) => {
            let wake = Wake::new().unwrap();
            let notifier = wake.notifier();
            assert_eq!(
                notifier.duplicate_notification_fd().unwrap_err().kind(),
                ErrorKind::Unsupported
            );
            drop(wake);
            notifier.notify();
            assert_eq!(
                notifier.duplicate_notification_fd().unwrap_err().kind(),
                ErrorKind::BrokenPipe
            );
        }
    }
}

#[test]
fn full_pipe_never_blocks_and_one_clear_drains_a_burst() {
    let wake = Wake::new().unwrap();
    let notifier = wake.notifier();
    let (done, finished) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        for _ in 0..262_144 {
            notifier.notify();
        }
        done.send(()).unwrap();
    });
    finished.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.join().unwrap();
    // One byte per write. Fewer bytes than attempts proves we hit a full pipe.
    let pending = rustix::io::ioctl_fionread(&wake).unwrap();
    assert!((1..262_144).contains(&pending));
    assert!(wake.wait(Some(Instant::now())).unwrap());
    wake.clear().unwrap();
    assert!(!wake.wait(Some(Instant::now())).unwrap());
    wake.notifier().notify();
    assert!(wake.wait(Some(Instant::now())).unwrap());
}

#[test]
fn dropping_the_owner_during_publication_keeps_the_reader_for_the_write() {
    let (send, receive) = mpsc::sync_channel::<sophia_wake::Notifier>(0);
    let worker = std::thread::spawn(move || {
        for notifier in receive {
            notifier.notify();
        }
    });
    for _ in 0..512 {
        let wake = Wake::new().unwrap();
        send.send(wake.notifier()).unwrap();
        drop(wake);
    }
    drop(send);
    worker.join().unwrap();
}
