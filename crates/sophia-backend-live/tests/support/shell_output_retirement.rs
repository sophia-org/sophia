#![cfg(test)]
use super::*;

#[test]
fn retiring_a_bar_keeps_other_outputs_and_their_queued_claims() {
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
    let grant = sophia_protocol::ContentGrant {
        connection_epoch: 7,
        content_grant_epoch: 9,
    };
    let output = sophia_protocol::ContentOutputId {
        id: b.raw(),
        generation: 2,
    };
    let bar_a = (a, LiveShellContentLayer::Shell);
    let bar_b = (b, LiveShellContentLayer::Shell);
    let launcher = (b, LiveShellContentLayer::Launcher);
    let frame = LiveProductionNativeFrameId::from_raw(12);
    runtime.retained_projection_retirements.extend([
        (bar_a, grant),
        (bar_b, grant),
        (launcher, grant),
    ]);
    runtime.bind_shell_retirement_claims(&BTreeMap::from([(b, frame)]));
    runtime.covered_candidates.insert(bar_b, (grant, output, 3));
    let mut other = grant;
    other.connection_epoch += 1;
    runtime.retire_shell_bar(other, output);
    assert!(runtime.shell_candidate_covered(output, grant, 3));
    assert_eq!(runtime.queued_shell_retirements[&(b, frame)].len(), 2);
    runtime.retire_shell_bar(grant, output);
    runtime.retire_shell_bar(grant, output);
    assert!(!runtime.shell_candidate_covered(output, grant, 3));
    assert_eq!(runtime.retained_projection_retirements[&bar_a], grant);
    assert_eq!(
        runtime.queued_shell_retirements[&(b, frame)],
        BTreeMap::from([(launcher, grant)])
    );
}
