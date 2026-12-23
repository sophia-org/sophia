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
fn local_input_reports_interruption_before_ending_a_live_grant() {
    let stages = recorded(|status| {
        let (_f, mut seat, lock, catalog) = fixture();
        let who = Signer::new(42);
        who.enroll(&mut seat, who.policy(catalog.clone()), &lock, &catalog);
        let proof = who.prove(&mut seat, who.request(), &lock, &catalog);
        let indicator = seat
            .settle(&proof, Decision::InvokeStandingAssistant, &lock, &catalog)
            .unwrap()
            .unwrap();
        let streams = seat.presented(&indicator, None, &lock, &catalog).unwrap();
        let mut client = AdminClient::over(streams.commands.unwrap()).unwrap();
        assert_eq!(client.commands().unwrap(), catalog);
        seat.test_button();
        seat.record_assistant(status).unwrap();
        seat.interrupt_for_input(Stage::InputInterrupted);
        assert!(client.commands().is_err());
        seat.interrupt_for_input(Stage::InputInterrupted);
    });
    assert_eq!(stages, "InputInterrupted\nGrantEnded\nEnd\n");
}

#[test]
fn only_fixed_client_failure_labels_reach_the_status_file() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;
    let stages = recorded(|status| {
        for code in [40, 41, 42, 0, 77] {
            status.record(Stage::client_exit(Some(ExitStatus::from_raw(code << 8))));
        }
        status.record(Stage::client_exit(Some(ExitStatus::from_raw(9))));
        status.record(Stage::client_exit(None));
    });
    assert_eq!(
        stages,
        "ClientCommandUnconfirmed\nClientInspectionFailed\nClientFocusUnconfirmed\n\
         ClientExited\nClientExited\nClientExited\nClientExited\nEnd\n"
    );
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
