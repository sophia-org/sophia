//! Acceptance row "Enroll Reader and Writer from one executable … revoke
//! Writer, restart" of docs/sophia-operator-security.md. Both principals are
//! this one test process with different keys and different scopes. Each has
//! held a grant before Writer is revoked and Session is replaced.
//!
//! `checkpoint_child` in the parent already covers custody of the policy
//! file. This case adds what it leaves out: a revoked principal that held a
//! grant, replay of both earlier proofs and indicators, and per-principal
//! scope after the restart.
use super::*;

pub(super) fn assert_offline() {
    let devices = std::fs::read_to_string("/proc/net/dev").unwrap();
    let mut names = devices
        .lines()
        .skip(2)
        .map(|line| line.split_once(':').unwrap().0.trim());
    assert_eq!(names.next(), Some("lo"));
    assert!(names.next().is_none());
}

pub(super) fn catalog() -> ControlCatalog {
    ControlCatalog {
        generation: 5,
        commands: ["focus next", "focus previous"]
            .map(|name| ControlCommand {
                owner: ControlOwner::Policy,
                name: name.into(),
            })
            .into(),
    }
}

/// One fresh proof, keeping the signature so it can be replayed later.
fn proved(
    who: &Signer,
    seat: &mut AuthenticatedSeat,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
) -> (Statement, Vec<u8>) {
    seat.begin(who.request(), who.peer(), lock, catalog)
        .unwrap();
    let challenge = challenge(seat, lock, catalog);
    let armor = who.sign(&challenge);
    seat.submit_proof(challenge.statement.attempt, &armor)
        .unwrap();
    let Progress::Verified(statement) = progress(seat, lock, catalog).unwrap() else {
        panic!("missing verdict")
    };
    (statement, armor)
}

/// A standing invocation shown by the presenter, as a connected client.
fn granted(
    statement: &Statement,
    seat: &mut AuthenticatedSeat,
    lock: &SessionLockState,
    catalog: &ControlCatalog,
) -> (Indicator, AdminClient) {
    let indicator = seat
        .settle(statement, Decision::InvokeStandingAssistant, lock, catalog)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, None, lock, catalog).unwrap();
    let client = AdminClient::over(streams.commands.unwrap()).unwrap();
    (indicator, client)
}

#[test]
fn revoked_writer_and_restart_restore_no_grant() {
    let test = module_path!().split_once("::").unwrap().1;
    checkpoint_process(
        &format!("{test}::restart_child"),
        std::process::Stdio::null(),
    );
}

#[test]
#[ignore = "run by revoked_writer_and_restart_restore_no_grant in a fresh user namespace"]
fn restart_child() {
    use std::{
        fs::{DirBuilder, File},
        os::unix::fs::DirBuilderExt,
    };
    assert_eq!(rustix::process::geteuid().as_raw(), 0);
    assert_eq!(
        std::env::current_dir().unwrap(),
        std::path::Path::new("/tmp")
    );
    let directory = |name: &str| {
        DirBuilder::new().mode(0o700).create(name).unwrap();
        File::open(name).unwrap()
    };
    let scope = checkpoint_scope(Desktop::Personal);
    let policies = directory("policies");
    let receipts = directory("receipts");
    assert_offline();
    let wide = catalog();
    let narrow = ControlCatalog {
        generation: 5,
        commands: vec![wide.commands[0].clone()],
    };
    let lock = SessionLockState::new();
    let reader = Signer::new(42);
    let writer = Signer::new(2);

    let first = Fixture::new();
    let (owner, file) = scope.create(&policies, &receipts).unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &first.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();
    reader.enroll(&mut seat, reader.policy(narrow.clone()), &lock, &wide);
    let (late, _peer) = std::os::unix::net::UnixStream::pair().unwrap();
    assert!(seat.bind_owner(late).is_err());
    writer.enroll(&mut seat, writer.policy(wide.clone()), &lock, &wide);

    let (reader_statement, reader_armor) = proved(&reader, &mut seat, &lock, &wide);
    let (reader_shown, mut reader_client) = granted(&reader_statement, &mut seat, &lock, &wide);
    assert_eq!(reader_client.commands().unwrap(), narrow);
    seat.interrupt();
    assert!(reader_client.commands().is_err());

    let (writer_statement, writer_armor) = proved(&writer, &mut seat, &lock, &wide);
    let (writer_shown, mut writer_client) = granted(&writer_statement, &mut seat, &lock, &wide);
    assert_eq!(writer_client.commands().unwrap(), wide);
    seat.remove(writer.principal());
    assert!(writer_client.commands().is_err());

    let receipt = seat.close_checkpoint().unwrap();
    owner.commit(receipt).unwrap();
    drop(first);

    let second = Fixture::new();
    let (owner, file) = scope.resume(&policies, &receipts).unwrap();
    let mut seat = AuthenticatedSeat::open_checkpoint(
        Desktop::Personal,
        &second.coordinator,
        file,
        owner.expected(),
    )
    .unwrap();

    // Neither grant returns, by its stream, its approval or its indicator.
    let mut console = owner::console(&mut seat);
    assert!(reader_client.commands().is_err());
    assert!(writer_client.commands().is_err());
    for (statement, shown) in [
        (&reader_statement, &reader_shown),
        (&writer_statement, &writer_shown),
    ] {
        for decision in [Decision::ApproveOnce, Decision::InvokeStandingAssistant] {
            assert!(seat.settle(statement, decision, &lock, &wide).is_err());
        }
        assert!(seat.presented(shown, None, &lock, &wide).is_err());
    }

    // Writer cannot authenticate, enroll again or borrow Reader's name, and
    // Reader's request is not accepted over Writer's transport.
    assert!(
        seat.begin(writer.request(), writer.peer(), &lock, &wide)
            .is_err()
    );
    let again = Request::Enroll(writer.policy(wide.clone()));
    assert!(seat.begin(again, writer.peer(), &lock, &wide).is_err());
    let mut borrowed = writer.policy(narrow.clone());
    borrowed.principal = reader.principal();
    let borrowed = Request::Enroll(borrowed);
    assert!(seat.begin(borrowed, writer.peer(), &lock, &wide).is_err());
    assert!(
        seat.begin(reader.request(), writer.peer(), &lock, &wide)
            .is_err()
    );

    // A signature from before the restart answers no new challenge.
    assert!(
        seat.begin(reader.request(), reader.relay_on([7; 32]), &lock, &wide)
            .is_err()
    );
    for armor in [&reader_armor, &writer_armor] {
        seat.begin(reader.request(), reader.peer(), &lock, &wide)
            .unwrap();
        let fresh = challenge(&mut seat, &lock, &wide);
        assert!(fresh.statement != reader_statement);
        seat.submit_proof(fresh.statement.attempt, armor).unwrap();
        assert!(progress(&mut seat, &lock, &wide).is_err());
    }

    // Reader authenticates afresh and gets exactly Reader's scope.
    let (statement, _) = proved(&reader, &mut seat, &lock, &wide);
    assert!(statement.seat != reader_statement.seat);
    assert!(statement.attempt > writer_statement.attempt);
    assert!(statement.policy == reader_statement.policy);
    let mut display = TrialDisplay::new();
    let (_shown, mut client) =
        owner::standing_grant(&mut seat, &mut display, &mut console, &lock, &wide);
    assert_eq!(client.commands().unwrap(), narrow);

    let receipt = seat.close_checkpoint().unwrap();
    owner.commit(receipt).unwrap();
    assert!(client.commands().is_err());

    let scope = checkpoint_scope(Desktop::Disposable);
    // A disposable checkpoint remembers permission to ask for input.
    // Neither the chosen window nor the old approval is reusable.
    for access in [
        WindowAccess::Input,
        WindowAccess::ReadToggle,
        WindowAccess::ActivateToggle,
        WindowAccess::CopyFromWindow,
        WindowAccess::PasteToWindow,
    ] {
        let policies = directory(&format!("driver-policies-{access:?}"));
        let receipts = directory(&format!("driver-receipts-{access:?}"));
        let (owner, file) = scope.create(&policies, &receipts).unwrap();
        let mut input = AuthenticatedSeat::open_checkpoint(
            Desktop::Disposable,
            &second.coordinator,
            file,
            owner.expected(),
        )
        .unwrap();
        let driver = Signer::new(7);
        let mut policy = driver.policy(wide.clone());
        policy.commands.commands.clear();
        policy.profile = OperatorProfile::Isolated;
        policy.consent = AssistantConsent::AskEveryTime;
        policy.window_access = Some(access);
        driver.enroll(&mut input, policy, &lock, &wide);
        let request = |name| Request::Drive {
            principal: driver.principal(),
            lease_ms: 5000,
            window: WindowInput {
                application_session: NonZeroU64::MIN,
                seat: sophia_protocol::SeatId::from_raw(1),
                window: sophia_9p_authority::driver::Window::parse(name).unwrap(),
                namespace: sophia_protocol::NamespaceId::from_raw(4),
                driver: sophia_protocol::ClientAdmissionId::from_raw(3),
                driver_namespace: sophia_protocol::NamespaceId::from_raw(5),
                demo: None,
            },
        };
        let old = driver.prove(&mut input, request(b"0000000000000001"), &lock, &wide);
        let old_indicator = input
            .settle(&old, Decision::ApproveOnce, &lock, &wide)
            .unwrap()
            .unwrap();
        let _held = input.presented(&old_indicator, None, &lock, &wide).unwrap();
        owner.commit(input.close_checkpoint().unwrap()).unwrap();
        let (owner, file) = scope.resume(&policies, &receipts).unwrap();
        let mut input = AuthenticatedSeat::open_checkpoint(
            Desktop::Disposable,
            &second.coordinator,
            file,
            owner.expected(),
        )
        .unwrap();
        assert!(!input.needs_notice());
        assert!(input.presented(&old_indicator, None, &lock, &wide).is_err());
        assert!(
            input
                .begin(driver.request(), driver.peer(), &lock, &wide)
                .is_err()
        );
        let fresh = driver.prove(&mut input, request(b"0000000000000002"), &lock, &wide);
        assert!(old.policy == fresh.policy && old.window != fresh.window && old.seat != fresh.seat);
        assert!(
            input
                .settle(&old, Decision::ApproveOnce, &lock, &wide)
                .is_err()
        );
        assert!(
            input
                .settle(&fresh, Decision::ApproveOnce, &lock, &wide)
                .unwrap()
                .is_some()
        );
        owner.commit(input.close_checkpoint().unwrap()).unwrap();
    }

    // A disposable checkpoint remembers which desktop permissions a principal
    // may ask for. The earlier approval, indicator and streams stay dead.
    for access in [
        DesktopAccess::Input,
        DesktopAccess::Frames,
        DesktopAccess::InputAndFrames,
        DesktopAccess::LaunchWitness,
        DesktopAccess::Capture,
    ] {
        let policies = directory(&format!("desktop-policies-{access:?}"));
        let receipts = directory(&format!("desktop-receipts-{access:?}"));
        let (owner, file) = scope.create(&policies, &receipts).unwrap();
        let mut desktop = AuthenticatedSeat::open_checkpoint(
            Desktop::Disposable,
            &second.coordinator,
            file,
            owner.expected(),
        )
        .unwrap();
        let operator = Signer::new(9);
        let mut policy = operator.policy(wide.clone());
        policy.commands.commands.clear();
        policy.profile = OperatorProfile::Operator;
        policy.consent = AssistantConsent::AskEveryTime;
        policy.desktop_access = Some(access);
        operator.enroll(&mut desktop, policy, &lock, &wide);
        let old = operator.prove(&mut desktop, operator.request(), &lock, &wide);
        assert!(old.window.is_none() && old.policy.desktop_access == Some(access));
        let old_indicator = desktop
            .settle(&old, Decision::ApproveOnce, &lock, &wide)
            .unwrap()
            .unwrap();
        let _held = desktop
            .presented(&old_indicator, None, &lock, &wide)
            .unwrap();
        owner.commit(desktop.close_checkpoint().unwrap()).unwrap();
        let (owner, file) = scope.resume(&policies, &receipts).unwrap();
        let mut desktop = AuthenticatedSeat::open_checkpoint(
            Desktop::Disposable,
            &second.coordinator,
            file,
            owner.expected(),
        )
        .unwrap();
        assert!(!desktop.needs_notice());
        assert!(
            desktop
                .presented(&old_indicator, None, &lock, &wide)
                .is_err()
        );
        assert!(
            desktop
                .settle(&old, Decision::ApproveOnce, &lock, &wide)
                .is_err()
        );
        // The restored enrollment keeps its exact scope and nothing wider.
        let fresh = operator.prove(&mut desktop, operator.request(), &lock, &wide);
        assert!(old.policy == fresh.policy && old.seat != fresh.seat && fresh.window.is_none());
        assert!(
            desktop
                .settle(&old, Decision::ApproveOnce, &lock, &wide)
                .is_err()
        );
        assert!(
            desktop
                .settle(&fresh, Decision::ApproveOnce, &lock, &wide)
                .unwrap()
                .is_some()
        );
        owner.commit(desktop.close_checkpoint().unwrap()).unwrap();
    }
}
