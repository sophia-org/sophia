use super::*;

#[test]
fn shell_feedback_advances_only_for_an_exact_live_claim_once() {
    let a = OutputId::from_raw(1);
    let b = OutputId::from_raw(2);
    let heads = [a, b].map(|id| HeadlessOutput {
        id,
        size: Size {
            width: 640,
            height: 480,
        },
        scale: 1,
    });
    let mut runtime = LiveProductionVisualRuntime::new(&heads, None).unwrap();
    let frame = LiveProductionNativeFrameId::from_raw(9);
    let other = LiveProductionNativeFrameId::from_raw(10);
    let grant = sophia_protocol::ContentGrant {
        connection_epoch: 7,
        content_grant_epoch: 1,
    };
    let start = runtime.shell_retirement_serial();
    runtime.retained_projection_retirements.extend([
        ((a, LiveShellContentLayer::Shell), grant),
        ((b, LiveShellContentLayer::Shell), grant),
    ]);
    runtime.bind_shell_retirement_claims(&BTreeMap::from([(a, frame), (b, other)]));
    runtime.settle_shell_retirement_claims(b, frame);
    runtime.settle_shell_retirement_claims(a, other);
    assert_eq!(runtime.shell_retirement_serial(), start);

    runtime.settle_shell_retirement_claims(a, frame);
    let after = runtime.shell_retirement_serial();
    assert_ne!(after, start);
    runtime.settle_shell_retirement_claims(a, frame);
    assert_eq!(runtime.revoke_shell_content_retirement_claims(grant), 1);
    runtime.settle_shell_retirement_claims(b, other);
    assert_eq!(runtime.shell_retirement_serial(), after);
}
