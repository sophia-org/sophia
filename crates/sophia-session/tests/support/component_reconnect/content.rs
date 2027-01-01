//! Supply only the concrete-native submission boundary. Projection, resource
//! ownership, Prepared and the Session pending record are real; the shared
//! deterministic backend target replaces device submission. Observation later
//! runs the unchanged Session completion consumer.
use super::*;
use sophia_backend_live::{LiveShellContentLayer, session_content_fixture::SessionContentFixture};

pub(in crate::live_session) fn prepare(
    content: &mut LiveContentSession,
    transport: &mut ShellTransportConnection<'_>,
    fixture: &mut SessionContentFixture,
    descriptor: HeadlessOutput,
    bundle: ContentRenderBundle,
) {
    prepare_on(content, transport, fixture, &[descriptor], bundle);
}

pub(in crate::live_session) fn prepare_on(
    content: &mut LiveContentSession,
    transport: &mut ShellTransportConnection<'_>,
    fixture: &mut SessionContentFixture,
    outputs: &[HeadlessOutput],
    bundle: ContentRenderBundle,
) {
    let descriptor = *outputs
        .iter()
        .find(|o| o.id.raw() == bundle.output.id)
        .unwrap();
    let allocations = transport.content_allocation_snapshots();
    let frame = project_render_bundle(&bundle, descriptor, bundle.output, &allocations).unwrap();
    let bounds = crate::live_session::wm_output_bounds(outputs);
    let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
    let bands = candidate_bands(&bundle, &allocations, &bounds, root).unwrap();
    let layer = if transport.supports_native_launcher() {
        LiveShellContentLayer::Launcher
    } else {
        persistent_layer(transport)
    };
    fixture.admit(frame, layer).unwrap();
    let grant = transport.content_grant().unwrap();
    transport
        .content_prepared(
            grant,
            bundle.output,
            bundle.candidate_generation,
            1,
            1,
            crate::shell_component_connections::content_now_msec(),
        )
        .unwrap();
    if content.published_facts.is_empty() {
        content.published_facts = outputs
            .iter()
            .map(|&o| content.output_facts_entry(o).unwrap())
            .collect();
        content.facts_generation = 1;
    }
    content.pending.push(PendingPresentation {
        #[cfg(all(
            feature = "experimental-panel-loan",
            target_os = "linux",
            target_pointer_width = "64",
            target_has_atomic = "64"
        ))]
        sheet: None,
        catalog: None,
        grant,
        output: bundle.output,
        #[cfg(feature = "experimental-output-bindings")]
        binding_generation: content.stream_generation(transport, bundle.output).unwrap(),
        candidate_generation: bundle.candidate_generation,
        bands,
        allocations: bundle.surfaces.iter().map(|s| s.allocation).collect(),
    });
}

/// How many outputs this connection was told of.
#[cfg(all(
    feature = "native-pixel-popout",
    feature = "native-session",
    target_os = "linux",
    target_arch = "x86_64"
))]
pub(in crate::live_session) fn told_outputs(content: &LiveContentSession) -> usize {
    content.published_facts.len()
}

/// The ordinary projection of `bundle`, as `prepare` admits it. Its only
/// caller is the combined lane's harness.
#[cfg(feature = "experimental-combined-frame-job")]
pub(in crate::live_session) fn project(
    transport: &mut ShellTransportConnection<'_>,
    descriptor: HeadlessOutput,
    bundle: &ContentRenderBundle,
) -> LiveShellContentFrame {
    let allocations = transport.content_allocation_snapshots();
    project_render_bundle(bundle, descriptor, bundle.output, &allocations).unwrap()
}

/// The lane published output facts generation 1 itself
/// (`wire::allocate_extent`); the bar's real service adopts them, as
/// `prepare` does, rather than publish that generation again. G3-5c only.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session"
))]
pub(in crate::live_session) fn adopt_lane_facts(
    content: &mut LiveContentSession,
    descriptor: HeadlessOutput,
) {
    content.published_facts = vec![content.output_facts_entry(descriptor).unwrap()];
    content.facts_generation = 1;
}

/// The candidates `content` holds as pending presentation. G3-5c only.
#[cfg(all(
    feature = "experimental-combined-frame-job",
    feature = "experimental-native-frame-transaction",
    feature = "native-session"
))]
pub(in crate::live_session) fn pending_presentations(
    content: &LiveContentSession,
) -> Vec<(sophia_protocol::ContentGrant, ContentOutputId, u64)> {
    content
        .pending
        .iter()
        .map(|pending| (pending.grant, pending.output, pending.candidate_generation))
        .collect()
}
