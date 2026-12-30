//! The real helper behind the real owner. Needs the current helper installed
//! at its fixed path, so a private mount namespace has to supply it.
#![cfg(test)]
use super::*;
use std::os::unix::fs::FileExt;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

const LENGTH: usize = 4096;

fn images(count: usize) -> Vec<ResidentPixels> {
    let extent = ResidentPixels::extent(LENGTH).unwrap();
    let mut images: Vec<_> = (0..count)
        .map(|_| ResidentPixels::reserve_intake(LENGTH, extent).unwrap())
        .collect();
    ResidentPixels::pin_panel(&mut images.iter_mut().collect::<Vec<_>>()).unwrap();
    images
}

fn job(deadline: Duration) -> Job {
    Job {
        format: 1,
        stride: 64,
        area: [0, 0, 16, 64],
        deadline: Instant::now() + deadline,
    }
}

fn finish(worker: &mut Worker, image: &mut ResidentPixels) -> io::Result<Report> {
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        match worker.finish(image) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(1));
            }
            other => return other,
        }
    }
}

fn reaped(exit: &Exit) {
    let end = Instant::now() + Duration::from_secs(3);
    while !exit.reaped() {
        assert!(Instant::now() < end, "helper was not reaped");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn four_images_of_different_lengths_are_refused() {
    let mut images = [LENGTH, LENGTH, LENGTH, 2 * LENGTH].map(|length| {
        let extent = ResidentPixels::extent(length).unwrap();
        ResidentPixels::reserve_intake(length, extent).unwrap()
    });
    let error = Worker::start_four(images.each_mut(), || {}).err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    for image in images {
        image.release().unwrap();
    }
}

#[test]
#[ignore = "needs the current helper at /usr/bin/sophia-intake"]
fn one_helper_fills_four_images_one_job_at_a_time() {
    let retired = Arc::new(AtomicUsize::new(0));
    let count = retired.clone();
    let mut images = images(4);
    let [a, b, c, d] = &mut images[..] else {
        unreachable!()
    };
    let (mut worker, source, exit) = Worker::start_four([a, b, c, d], move || {
        count.fetch_add(1, Ordering::Release);
    })
    .unwrap();
    for (turn, at) in [3, 0, 2, 1, 3].into_iter().enumerate() {
        source.write_all_at(&[turn as u8 + 1; LENGTH], 0).unwrap();
        worker
            .begin(&mut images[at], job(Duration::from_secs(2)))
            .unwrap();
        let other = (at + 1) % 4;
        assert_eq!(
            worker
                .begin(&mut images[other], job(Duration::from_secs(2)))
                .unwrap_err()
                .kind(),
            io::ErrorKind::WouldBlock
        );
        // Another image cannot take this completion.
        assert!(worker.finish(&mut images[other]).is_err());
        let report = finish(&mut worker, &mut images[at]).unwrap();
        assert_eq!((report.copied, report.reads), (LENGTH as u64, 1));
    }
    let first: Vec<u8> = images.iter().map(|i| i.bytes()[0]).collect();
    assert_eq!(first, [2, 4, 3, 5]);
    assert_eq!(retired.load(Ordering::Acquire), 0);
    drop(worker);
    reaped(&exit);
    assert_eq!(retired.load(Ordering::Acquire), 1);
    for image in images {
        image.release().unwrap();
    }
}

#[test]
#[ignore = "needs the current helper at /usr/bin/sophia-intake"]
fn a_failed_job_ends_the_helper_for_all_four_images() {
    let mut images = images(4);
    let [a, b, c, d] = &mut images[..] else {
        unreachable!()
    };
    let (mut worker, source, exit) = Worker::start_four([a, b, c, d], || {}).unwrap();
    // Colour above alpha is not a premultiplied pixel.
    source.write_all_at(&[9, 9, 9, 1], 0).unwrap();
    worker
        .begin(&mut images[2], job(Duration::from_secs(2)))
        .unwrap();
    assert_eq!(
        finish(&mut worker, &mut images[2]).err().unwrap().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(
        worker
            .begin(&mut images[0], job(Duration::from_secs(2)))
            .is_err()
    );
    drop(worker);
    reaped(&exit);
}
