type PlaneFiles = (u8, [Option<std::os::fd::OwnedFd>; 4]);

/// The lease a facade makes from a worker's finished frame, and how often the
/// worker has been told to release it.
pub(crate) fn lease_with_files(
    descriptor: super::LiveRendererScanoutBufferDescriptor,
    exported: Option<std::io::Result<PlaneFiles>>,
) -> (
    super::NativeGbmRendererWorkerScanoutLease,
    impl FnMut() -> usize,
) {
    let (mut facade, commands, results) = correlated_facade();
    let target = LiveGbmEglFrameTargetRecord::new(descriptor.size);
    facade
        .submit_with_capture(target, capture_job(capture_identity(12), 17), vec![], None, false)
        .unwrap();
    let WorkerCommand::Render {
        request_id, frame, ..
    } = commands.recv().unwrap()
    else {
        panic!("render")
    };
    let mut outcome = exported_outcome();
    let WorkerOutcome::Exported {
        descriptor: sent,
        files,
        lease_id,
        ..
    } = &mut outcome
    else {
        unreachable!()
    };
    *sent = descriptor;
    *files = exported.map(super::WorkerFrameFiles::new);
    let issued = *lease_id;
    let correlation = super::frame_correlation(&frame, Some(request_id));
    results
        .send(correlated_result(correlation, outcome))
        .unwrap();
    let super::WorkerPoll::Exported(lease) = facade.poll() else {
        panic!("an exported frame")
    };
    let mut released = 0;
    (lease, move || {
        // The facade's own commands are not releases.
        released += commands
            .try_iter()
            .filter(|command| {
                matches!(command, WorkerCommand::Release { lease_id, .. } if *lease_id == issued)
            })
            .count();
        released
    })
}

/// Plane files, each with a peer that sees when its last copy is closed.
pub(crate) fn watched_files(count: u8) -> (PlaneFiles, Vec<std::os::unix::net::UnixStream>) {
    let mut files = [const { None }; 4];
    let mut peers = Vec::new();
    for slot in files.iter_mut().take(usize::from(count)) {
        let (file, peer) = std::os::unix::net::UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        *slot = Some(file.into());
        peers.push(peer);
    }
    ((count, files), peers)
}

pub(crate) fn closed(mut peer: &std::os::unix::net::UnixStream) -> bool {
    match std::io::Read::read(&mut peer, &mut [0]) {
        Ok(0) => true,
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => false,
        other => panic!("unexpected read: {other:?}"),
    }
}

#[test]
fn a_refused_duplicate_closes_the_ones_before_it_and_keeps_its_error() {
    let (files, peers) = watched_files(3);
    let files = super::WorkerFrameFiles::new(Ok(files));
    let mut calls = 0;
    let error = files
        .duplicate_with(|file| {
            calls += 1;
            if calls == 3 {
                return Err(std::io::Error::from_raw_os_error(24));
            }
            file.try_clone()
        })
        .unwrap_err();
    assert_eq!((calls, error.raw_os_error()), (3, Some(24)));
    assert!(peers.iter().all(|peer| !closed(peer)), "the lease's own");
    drop(files);
    assert!(peers.iter().all(closed), "no duplicate is left open");

    // A missing plane, and counts that fit no frame.
    let (mut files, _peers) = watched_files(2);
    files.1[1] = None;
    for files in [files, (0, [const { None }; 4]), (5, [const { None }; 4])] {
        let error = super::WorkerFrameFiles::new(Ok(files)).duplicate();
        assert_eq!(
            error.unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn a_worker_exports_files_only_for_an_output_that_asked() {
    for asked in [false, true] {
        let (facade, _commands, reply) = correlated_facade();
        let state = super::service::WorkerOutputState::new(
            reply,
            Default::default(),
            std::sync::Arc::clone(&facade.claim),
            asked,
        );
        let mut calls = 0;
        let files = state.frame_files(|| {
            calls += 1;
            Err(std::io::Error::from_raw_os_error(24))
        });
        assert_eq!((calls, files.is_some()), (usize::from(asked), asked));
        if let Some(files) = files {
            let error = files.duplicate().unwrap_err();
            assert_eq!(error.raw_os_error(), Some(24));
        }
    }
}

#[test]
fn only_a_borrowing_exporter_asks_its_worker_for_files() {
    use crate::{
        LibdrmNativePlaneFormatSnapshot as Snapshot,
        LibdrmNativePlaneFormatSnapshotUnknown as Unknown,
    };
    for borrows in [false, true] {
        let (core, commands, resume) = inventory_test_core(32);
        resume.send(()).unwrap();
        let mut exporter =
            crate::NativeGbmRenderedScanoutBufferDiscoveryExporter::new(MissingWorkerDevice);
        if borrows {
            let plane = Snapshot::unavailable(13, Unknown::Unavailable);
            exporter = exporter
                .with_donor_frame_plan(crate::DonorFramePlan::new(&plane, Some(false)).unwrap());
        }
        exporter.attach_shared_worker(&core);
        let WorkerCommand::Register { exports_files, .. } = commands.recv().unwrap() else {
            panic!("register")
        };
        assert_eq!(exports_files, borrows);
    }
}

#[test]
#[ignore = "requires SOPHIA_TEST_RENDER_NODE; a real linear frame for another card"]
fn native_worker_hands_over_the_files_of_a_linear_frame() {
    let path = std::env::var_os("SOPHIA_TEST_RENDER_NODE").expect("explicit render-node grant");
    let device = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path);
    let core = super::NativeGbmRendererWorkerCore::spawn(device).unwrap();
    for asked in [false, true] {
        let key = LiveRendererWorkerOutputKey::from_raw(902 + u64::from(asked));
        let mut facade = core.attach_output(key, asked);
        let target = LiveGbmEglFrameTargetRecord::new(Size {
            width: 64,
            height: 64,
        });
        facade
            .submit_with_capture(target, capture_job(capture_identity(1), 17), vec![0], None, false)
            .unwrap();
        let start = std::time::Instant::now();
        let lease = loop {
            match facade.poll() {
                super::WorkerPoll::Exported(lease) => break lease,
                super::WorkerPoll::Pending { .. } => {
                    assert!(start.elapsed() < Duration::from_secs(10));
                    std::thread::sleep(Duration::from_millis(1));
                }
                super::WorkerPoll::Failed(detail) => panic!("native frame failed: {detail:?}"),
                _ => panic!("native frame did not export"),
            }
        };
        let files = lease.export_scanout_dma_buf_fds().unwrap();
        assert_eq!(files.is_some(), asked);
        if let Some((count, files)) = files {
            assert_eq!(count, lease.descriptor().plane_count);
            assert_eq!(files.iter().flatten().count(), usize::from(count));
        }
    }
}
