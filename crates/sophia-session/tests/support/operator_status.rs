//! Only fixed stage outcomes reach the private, bounded login file.
use super::*;
use crate::diagnostics::assistant::{Recorder, Stage, record_login};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
};

pub(super) fn recorded(run: impl FnOnce(Recorder)) -> String {
    let mut nonce = [0; 8];
    rustix::rand::getrandom(&mut nonce, rustix::rand::GetRandomFlags::empty()).unwrap();
    let root = std::env::temp_dir().join(format!("review-{}", u64::from_le_bytes(nonce)));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    let path = root.join(format!("sophia-assistant-{}.status", std::process::id()));
    record_login(&root, run).unwrap();
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    assert!(record_login(&root, |_| panic!("reused a status file")).is_err());
    let text = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(root).unwrap();
    text
}

#[test]
fn delayed_mirror_never_reports_coverage_or_a_grant() {
    let stages = recorded(|status| {
        let (_f, mut seat, lock, catalog) = fixture();
        let _console = owner::console(&mut seat);
        seat.test_button();
        seat.record_assistant(status).unwrap();
        let who = Signer::new(42);
        let mut display = TrialDisplay::new();
        display.delay = Some(TrialDisplay::outputs()[1].id);
        who.prove(
            &mut seat,
            Request::Enroll(who.policy(catalog.clone())),
            &lock,
            &catalog,
        );
        for _ in 0..3 {
            assert!(seat.present_on(&mut display).unwrap().is_none());
        }
        seat.interrupt_for_input(Stage::InputInterrupted);
        assert!(!seat.admission_pending());
        assert!(seat.try_request(&lock, catalog.generation).is_none());
    });
    assert_eq!(stages, "ReviewQueued\nInputInterrupted\nCancelled\nEnd\n");
}

#[test]
fn a_full_status_file_stops_with_an_explicit_limit() {
    let stages = recorded(|status| {
        for _ in 0..1024 {
            status.record(Stage::RequestRejected);
        }
    });
    assert_eq!(stages, "RequestRejected\n".repeat(128) + "Limit\n");
}
