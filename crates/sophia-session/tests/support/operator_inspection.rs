//! Session runs its inspection service in every login with an agent. Only a
//! policy that names the service's present generation gets anything of it.
use super::*;
use sophia_runtime::inspection::InspectionService;

/// The streams of one approved use, with `approved` in the policy and `source`
/// from the running service.
fn issue(
    approved: Option<NonZeroU64>,
    source: Option<OperatorInspectionSource>,
) -> (io::Result<OperatorStreams>, AuthenticatedSeat, Fixture) {
    let (f, mut seat, lock, catalog) = fixture();
    let signer = Signer::new(42);
    let mut policy = signer.policy(catalog.clone());
    policy.consent = AssistantConsent::AskEveryTime;
    policy.inspection = approved;
    signer.enroll(&mut seat, policy, &lock, &catalog);
    let s = signer.prove(&mut seat, signer.request(), &lock, &catalog);
    let indicator = seat
        .settle(&s, Decision::ApproveOnce, &lock, &catalog)
        .unwrap()
        .unwrap();
    let streams = seat.presented(&indicator, source, &lock, &catalog);
    signer.visible.set(Some(indicator));
    (streams, seat, f)
}

fn service() -> (InspectionService, NonZeroU64) {
    let mut service = InspectionService::private().unwrap();
    service.fence(9, None).unwrap();
    let generation = service.generation().and_then(NonZeroU64::new).unwrap();
    (service, generation)
}

#[test]
fn a_running_service_gives_nothing_to_a_policy_without_inspection() {
    let (service, _) = service();
    let (streams, seat, _f) = issue(None, service.operator_source());
    let streams = streams.unwrap();
    assert!(streams.commands.is_some() && streams.inspection.is_none());
    assert!(streams.input.is_none() && streams.desktop.is_none());
    assert!(seat.needs_notice(), "the grant runs");
}

#[test]
fn approved_inspection_needs_the_service_of_its_own_generation() {
    let (mut service, approved) = service();
    let (streams, seat, _f) = issue(Some(approved), service.operator_source());
    assert!(streams.unwrap().inspection.is_some());
    assert!(seat.needs_notice());

    service.fence(10, None).unwrap();
    assert_ne!(service.generation(), Some(approved.get()));
    for source in [None, service.operator_source()] {
        let (streams, seat, _f) = issue(Some(approved), source);
        assert_eq!(
            streams.err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!seat.needs_notice());
    }
}
