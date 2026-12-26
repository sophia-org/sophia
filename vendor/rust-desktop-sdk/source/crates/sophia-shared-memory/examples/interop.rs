//! Optional Linux cross-check with the independently built C custody test.
#[cfg(target_os = "linux")]
fn main() {
    use sophia_shared_memory::{Layout, ProducerRing, WritableRegion};
    use std::os::fd::BorrowedFd;
    use std::process::Command;
    let program = std::env::args_os()
        .nth(1)
        .expect("path to C shared_memory_test");
    let check = |mode: &str, file: BorrowedFd<'_>| {
        // Command passes exactly one selected file as stdin across exec.
        assert!(
            Command::new(&program)
                .arg(mode)
                .stdin(file.try_clone_to_owned().unwrap())
                .status()
                .unwrap()
                .success()
        );
    };
    let mut writer = WritableRegion::new(4097).unwrap();
    writer.bytes_mut().fill(81);
    let frame = writer.freeze().unwrap();
    check("--frozen-stdin", frame.descriptor());
    let mut ring = ProducerRing::new(Layout::new(2, 4100).unwrap(), 77).unwrap();
    let reader = ring.reader().unwrap();
    for b in [1, 2, 3, 4] {
        let mut fill = ring.acquire(4100).unwrap();
        fill.bytes_mut().fill(b);
        let offer = fill.publish();
        if b == 4 {
            assert_eq!((offer.slot, offer.generation), (1, 4));
            check("--ring-stdin", reader.descriptor());
        }
        ring.release(offer).unwrap();
    }
    println!("Rust to C frozen and ring import PASS");
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Linux file imports only");
    std::process::exit(77);
}
