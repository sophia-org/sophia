//! t543 cut 1: a pull bar is served on one output. The role, wire, facts,
//! allocation service, work area and window manager's committed primary are
//! real. Supplied: the pull profile itself, whose negotiation needs a
//! supervised source, so the ordinary bar is given its placement rule here.
use super::*;
use crate::live_output_authority::LiveOutputAuthorityOwner;
use crate::live_session::LivePublicPolicyState;
use crate::live_session::metadata_shell::panel_service::Placement;

#[cfg(all(
    feature = "experimental-target-pointer",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "one_output_guest.rs"]
mod guest;
#[cfg(all(
    feature = "native-pixel-popout",
    feature = "native-session",
    target_os = "linux",
    target_arch = "x86_64"
))]
#[path = "bar_matrix_guest.rs"]
mod matrix;

#[path = "one_output_change.rs"]
mod change;

const LEFT: OutputId = OutputId::from_raw(1);
const RIGHT: OutputId = OutputId::from_raw(2);

fn content_id(output: OutputId) -> ContentOutputId {
    ContentOutputId {
        id: output.raw(),
        ..OUTPUT
    }
}

fn head(output: OutputId) -> HeadlessOutput {
    HeadlessOutput {
        id: output,
        ..super::output()
    }
}

fn snapshot(primary: OutputId) -> OutputAuthoritySnapshot {
    let mode = DisplayModeId::from_raw(1);
    OutputAuthoritySnapshot {
        topology_epoch: 1,
        primary_output: primary,
        heads: [LEFT, RIGHT]
            .map(|output| OutputHeadDescriptor {
                head: DisplayHeadId::from_raw(output.raw()),
                generation: 1,
                label: format!("head-{}", output.raw()),
                connected: true,
                enabled: true,
                vrr_capable: false,
                transforms: OutputTransformSet::ALL,
                current_mode: Some(mode),
                modes: vec![OutputModeDescriptor {
                    mode,
                    pixel_size: super::output().size,
                    refresh_millihz: 60_000,
                    preferred: true,
                }],
            })
            .into(),
        groups: [LEFT, RIGHT]
            .map(|output| OutputLogicalGroupState {
                output,
                generation: 1,
                logical: at(64 * (output.raw() as i32 - 1), 0),
                members: vec![OutputGroupMember {
                    head: DisplayHeadId::from_raw(output.raw()),
                    mapping: OutputHeadMapping::Exact,
                }],
            })
            .into(),
    }
}

fn at(x: i32, y: i32) -> Rect {
    Rect {
        x,
        y,
        width: 64,
        height: 32,
    }
}

/// A window manager that shows indicators and statuses on both outputs.
fn wm_on_both(primary: OutputId) -> (impl Sized, LiveWmSession) {
    let (root, mut wm) = LiveWmSession::supplied();
    let public = wm.public.as_mut().unwrap();
    public.selected_capabilities |= SOPHIA_WM_CAPABILITY_OUTPUT_ACTIONS;
    // The supplied window manager knows one output. Give it both.
    let scene = LivePublicPolicyState::initial_scene(&panel_heads(), LEFT, vec![]);
    public.reducer = sophia_engine::PolicyProjectionReducer::new(scene).unwrap();
    public.reducer.connect(1).unwrap();
    let request = public.reducer.issue_request(vec![LEFT, RIGHT]).unwrap();
    let outputs = [LEFT, RIGHT];
    assert_eq!(
        public.reducer.apply_proposal(&PolicyProjectionProposal {
            indicator_steps: vec![],
            transaction: TransactionId::from_raw(70),
            connection_epoch: request.connection_epoch,
            request_id: request.request_id,
            base_generation: request.scene_generation,
            active_output: LEFT,
            outputs: outputs
                .map(|output| PolicyOutputProjection {
                    output,
                    placements: vec![],
                    focus: None,
                })
                .into(),
            presentation: None,
            launch_contexts: vec![],
            output_launch_contexts: vec![],
            translation_groups: vec![],
            tab_groups: vec![],
            indicators: outputs
                .map(|output| PolicyProjectionIndicator {
                    output,
                    slot: 0,
                    indicator: 1,
                    action: Some(WmActionId::from_raw(output.raw())),
                    state_bits: 0,
                    label: format!("on {}", output.raw()),
                })
                .into(),
            output_statuses: outputs
                .map(|output| PolicyProjectionOutputStatus {
                    output,
                    focus_bits: 0,
                    layout: format!("layout {}", output.raw()),
                })
                .into(),
        }),
        PolicyProjectionOutcome::Committed
    );
    set_primary(&mut wm, primary);
    (root, wm)
}

fn set_primary(wm: &mut LiveWmSession, primary: OutputId) {
    wm.public.as_mut().unwrap().output_authority =
        Some(LiveOutputAuthorityOwner::new(1, snapshot(primary)).unwrap());
}

fn set_active(h: &mut Harness, output: OutputId) {
    let public = h.wm.as_mut().unwrap().public.as_mut().unwrap();
    public.active_output = output;
}

/// The ordinary bar connection under a pull bar's placement rule.
fn pull_bar(h: &mut Harness) -> (ComponentConnectionKey, ShellConnection) {
    let (key, peer) = wire::connect(&mut h.owner, 0);
    set_placement(h, key, Placement::Waiting { since: None });
    (key, peer)
}

fn set_placement(h: &mut Harness, key: ComponentConnectionKey, placement: Placement) {
    with_bar(h, key, |bar| bar.placement = placement);
}

fn with_bar<T>(
    h: &mut Harness,
    key: ComponentConnectionKey,
    read: impl FnOnce(&mut super::super::super::PanelComponentService) -> T,
) -> T {
    h.owner
        .with_service(key, |service, _| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("panel")
            };
            read(bar)
        })
        .unwrap()
}

fn facts(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
) -> ContentOutputFacts {
    let record = h.owner.with_service(key, |_, t| wire::read(t, peer).1);
    let ShellContentRecord::OutputFacts(facts) = record.unwrap() else {
        panic!("output facts")
    };
    facts
}

/// Shows one picture and returns the reserved spans.
fn show(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    heads: &[HeadlessOutput],
    output: OutputId,
) {
    let _pixels = h.submit_panel(key, peer, heads, content_id(output), 1, 1);
    h.backend.simulate_completion(output);
    with_bar_shown(h, key);
    h.owner
        .with_service(key, |_, t| wire::outcome(t, peer, 1, 2))
        .unwrap();
}

fn with_bar_shown(h: &mut Harness, key: ComponentConnectionKey) {
    let runtime = h.backend.runtime();
    h.owner
        .with_service(key, |service, t| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("panel")
            };
            assert!(bar.observe_presentation(t, runtime).unwrap());
        })
        .unwrap();
}

fn allocate(
    h: &mut Harness,
    key: ComponentConnectionKey,
    peer: &mut ShellConnection,
    heads: &[HeadlessOutput],
    bounds: &[(OutputId, Rect)],
    (allocation_request_id, output): (u64, OutputId),
) -> ContentAllocationResult {
    let request = ContentAllocationRequest {
        allocation_request_id,
        ..wire::panel_request(key.grant, content_id(output), 2)
    };
    h.owner
        .with_service(key, |_, t| {
            wire::send(t, peer, ShellContentRecord::AllocationRequest(request))
        })
        .unwrap();
    h.service_at(heads, bounds, ComponentPresentation::Active);
    let record = h.owner.with_service(key, |_, t| wire::read(t, peer).1);
    let ShellContentRecord::AllocationResult(result) = record.unwrap() else {
        panic!("allocation result")
    };
    result
}

#[test]
fn a_pull_bar_hears_of_the_committed_primary_and_nothing_else() {
    for primary in [LEFT, RIGHT] {
        let other = if primary == LEFT { RIGHT } else { LEFT };
        // Row order, focus and position must not matter. The offset pair starts
        // left of zero, and the stacked pair shares its columns.
        for (rows, places) in [
            ([LEFT, RIGHT], [at(0, 0), at(64, 0)]),
            ([RIGHT, LEFT], [at(0, 0), at(64, 0)]),
            ([LEFT, RIGHT], [at(-64, -8), at(0, 0)]),
            ([RIGHT, LEFT], [at(0, 0), at(0, 32)]),
        ] {
            let heads = rows.map(head);
            let bounds = [(rows[0], places[0]), (rows[1], places[1])];
            let mut h = Harness::new();
            h.backend = SessionContentFixture::new(&heads).unwrap();
            let (_root, wm) = wm_on_both(primary);
            h.wm = Some(wm);
            set_active(&mut h, other);
            let (key, mut peer) = pull_bar(&mut h);
            h.service_at(&heads, &bounds, ComponentPresentation::Active);

            let facts = facts(&mut h, key, &mut peer);
            let named: Vec<_> = facts.outputs.iter().map(|row| row.output.id).collect();
            assert_eq!(named, [primary.raw()]);
            let shown = h.read_indicators(key, &mut peer);
            assert_eq!(shown.active_output, None);
            assert_eq!(shown.statuses.len(), 1);
            assert_eq!(shown.statuses[0].output, primary);
            assert_eq!(
                shown.statuses[0].layout,
                format!("layout {}", primary.raw())
            );
            assert_eq!(shown.indicators.len(), 1);
            assert_eq!(shown.indicators[0].output, primary);
            assert_eq!(shown.indicators[0].label, format!("on {}", primary.raw()));

            // Focus on the bar's own output is told. Its return elsewhere too.
            set_active(&mut h, primary);
            h.service_at(&heads, &bounds, ComponentPresentation::Active);
            let shown = h.read_indicators(key, &mut peer);
            assert_eq!(shown.active_output, Some(primary));

            let refused = allocate(&mut h, key, &mut peer, &heads, &bounds, (1, other));
            assert_eq!(
                (refused.status, refused.reason),
                (2, ContentReason::OutputLost as u16)
            );
            let granted = allocate(&mut h, key, &mut peer, &heads, &bounds, (2, primary));
            assert_eq!((granted.status, granted.output), (1, content_id(primary)));

            show(&mut h, key, &mut peer, &heads, primary);
            h.service_at(&heads, &bounds, ComponentPresentation::Active);
            let root = crate::live_session::wm_root_bounds(&bounds).unwrap();
            let (_, place) = bounds.iter().find(|(id, _)| *id == primary).unwrap();
            let bands = h.owner.work_area_bands();
            assert_eq!(bands.len(), 1);
            assert_eq!(bands[0].output, primary);
            assert_eq!(
                (bands[0].band.span.start, bands[0].band.span.end),
                (place.x, place.x + place.width)
            );
            assert_eq!(bands[0].band.depth, place.y - root.y + 2);
        }
    }
}

/// The primary moves while the bar runs. The bar stays. The next launch follows
/// it, and takes the old picture and reservation off the output it left.
#[test]
fn a_moved_primary_is_followed_only_by_the_next_launch() {
    let heads = panel_heads();
    let bounds = crate::live_session::wm_output_bounds(&heads);
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (_root, wm) = wm_on_both(LEFT);
    h.wm = Some(wm);
    let (old, mut peer) = pull_bar(&mut h);
    h.service_on(&heads);
    facts(&mut h, old, &mut peer);
    allocate(&mut h, old, &mut peer, &heads, &bounds, (1, LEFT));
    show(&mut h, old, &mut peer, &heads, LEFT);

    set_primary(h.wm.as_mut().unwrap(), RIGHT);
    h.service_on(&heads);
    assert_eq!(
        with_bar(&mut h, old, |bar| bar.placement),
        Placement::On(LEFT)
    );
    let published = |h: &mut Harness, key| {
        h.owner
            .with_service(key, |_, t| t.content_allocation_snapshots())
            .unwrap()
    };
    assert_eq!(published(&mut h, old).len(), 1);
    assert_eq!(h.owner.work_area_bands()[0].output, LEFT);

    h.owner.stop(old).unwrap();
    drop(peer);
    h.owner
        .settle_revocations(Some(h.backend.runtime_mut()))
        .unwrap();
    // Until a successor is placed, the old bar keeps its picture and space.
    assert_eq!(h.owner.work_area_bands()[0].output, LEFT);
    assert!(shows(&mut h, LEFT, old));
    let (fresh, mut peer) = pull_bar(&mut h);
    h.service_on(&heads);
    let facts = facts(&mut h, fresh, &mut peer);
    assert_eq!(facts.outputs.len(), 1);
    assert_eq!(facts.outputs[0].output, content_id(RIGHT));
    assert!(h.owner.work_area_bands().is_empty());
    assert!(!shows(&mut h, LEFT, old), "the old picture was left behind");
}

/// Whether this bar is still on screen, after any repaint its picture is owed.
fn shows(h: &mut Harness, output: OutputId, key: ComponentConnectionKey) -> bool {
    h.backend.retry().unwrap();
    if h.backend.queued(output) {
        h.backend.simulate_submit(output);
        h.backend.simulate_completion(output);
    }
    let projections = h.backend.runtime().input_projections();
    projections
        .iter()
        .find(|projection| projection.output == output)
        .unwrap()
        .content
        .iter()
        .any(|binding| binding.grant == key.grant)
}

/// How long a bar waits for a primary before its attempt fails.
const WAIT: Duration = Duration::from_secs(5);

fn waited(h: &mut Harness, key: ComponentConnectionKey, time: Duration) {
    let since = Instant::now().checked_sub(time);
    set_placement(h, key, Placement::Waiting { since });
}

/// With no primary the bar hears of nothing, rather than of the first row.
#[test]
fn an_unknown_primary_is_waited_for_and_never_guessed() {
    let heads = panel_heads();
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = pull_bar(&mut h);
    h.service_on(&heads);
    let Placement::Waiting { since: Some(since) } = with_bar(&mut h, key, |bar| bar.placement)
    else {
        panic!("an output was guessed")
    };
    assert!(h.owner.authentication_wait(since) <= WAIT);
    h.owner
        .with_service(key, |_, t| t.poll_io().unwrap())
        .unwrap();
    assert!(peer.poll_content().unwrap().is_none());

    // A pass that only settles frames does not use up the wait.
    h.service_in(&heads, ComponentPresentation::Draining);
    assert_eq!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::Waiting { since: None }
    );

    // The primary arrives with the wait almost spent.
    waited(&mut h, key, WAIT - Duration::from_secs(1));
    h.service_on(&heads);
    assert!(matches!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::Waiting { .. }
    ));
    let (_root, wm) = wm_on_both(RIGHT);
    h.wm = Some(wm);
    h.service_on(&heads);
    let facts = facts(&mut h, key, &mut peer);
    assert_eq!(facts.outputs[0].output, content_id(RIGHT));
    // Once placed, the old limit is gone.
    h.service_on(&heads);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert!(with_bar(&mut h, key, |bar| bar.placement_deadline()).is_none());
}

/// The wait ends by itself, through the ordinary failure. Its grant is retired,
/// its retry is spaced, and a launch after the primary is known is served.
#[test]
fn a_primary_that_never_arrives_ends_the_attempt_and_leaves_nothing() {
    let heads = panel_heads();
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let mut delays = Vec::new();
    for _ in 0..4 {
        let (key, peer) = pull_bar(&mut h);
        waited(&mut h, key, WAIT);
        assert_eq!(h.owner.authentication_wait(Instant::now()), Duration::ZERO);
        h.service_on(&heads);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        assert!(h.owner.with_service(key, |_, _| ()).is_err());
        let retry = h.owner.retry_at[key.slot].unwrap();
        delays.push(retry.saturating_duration_since(Instant::now()));
        // The ended attempt must not keep waking the owner.
        assert_ne!(h.owner.authentication_wait(Instant::now()), Duration::ZERO);
        drop(peer);
        let left = h.owner.collect();
        assert!(left.quiescent(), "{left:?}");
    }
    assert!(delays[0] > Duration::ZERO);
    assert!(delays[3] > delays[0], "retries did not spread: {delays:?}");

    let (_root, wm) = wm_on_both(RIGHT);
    h.wm = Some(wm);
    let (key, mut peer) = pull_bar(&mut h);
    h.service_on(&heads);
    let facts = facts(&mut h, key, &mut peer);
    assert_eq!(facts.outputs.len(), 1);
    assert_eq!(facts.outputs[0].output, content_id(RIGHT));
}

#[test]
fn a_named_primary_that_is_missing_is_not_replaced_by_the_output_that_is_there() {
    let heads = panel_heads();
    let mut h = Harness::new();
    let (_root, wm) = wm_on_both(RIGHT);
    h.wm = Some(wm);
    let (key, _peer) = pull_bar(&mut h);
    h.service_on(&heads[..1]);
    assert!(matches!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::Waiting { since: Some(_) }
    ));
    // Without any primary, a sole output is certain.
    h.wm = None;
    h.service_on(&heads[..1]);
    assert_eq!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::On(LEFT)
    );
}

#[test]
fn only_the_loss_of_its_own_output_ends_a_pull_bar() {
    let heads = panel_heads();
    let mut h = Harness::new();
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (_root, wm) = wm_on_both(LEFT);
    h.wm = Some(wm);
    let (key, mut peer) = pull_bar(&mut h);
    h.service_on(&heads);
    facts(&mut h, key, &mut peer);
    h.service_on(&heads[..1]);
    let mut resized = heads;
    resized[1].size.width *= 2;
    h.service_on(&resized);
    // Losing or resizing the other output tells this bar nothing.
    let until = Instant::now() + Duration::from_millis(50);
    while Instant::now() < until {
        h.service_on(&resized);
        assert!(peer.poll_content().unwrap().is_none());
    }
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    h.service_on(&heads[1..]);
    assert_eq!(
        h.owner.phase(key).unwrap(),
        ComponentConnectionPhase::Revoked
    );
}

fn connector(
    head: OutputId,
    gpu: &str,
    name: &str,
) -> sophia_backend_live::LibdrmNativeOutputCapability {
    use sophia_backend_live::{
        LibdrmNativeOutputCapability, LibdrmNativeOutputTiming,
        LibdrmNativeVrrPropertyDiscoveryStatus,
    };
    let mode = LibdrmNativeOutputTiming::new(64, 32, 60_000);
    LibdrmNativeOutputCapability::new(
        head,
        head.raw() as u32,
        name,
        [mode],
        Some(mode),
        mode,
        LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
    )
    .unwrap()
    .with_gpu_identity(Some(gpu))
    .unwrap()
    .bind_head(sophia_engine::RenderHeadId::from_raw(head.raw()))
    .unwrap()
}

#[test]
fn a_preferred_connector_beats_primary_and_stays_pinned_after_a_change() {
    let heads = panel_heads();
    for (name, right, expected) in [
        ("HDMI-A-2", "HDMI-A-2", RIGHT),
        ("pci-b/DP-2", "DP-2", RIGHT),
        ("pci-a/DP-2", "DP-2", LEFT),
        ("unplugged", "HDMI-A-2", LEFT),
    ] {
        let (_root, mut wm) = wm_on_both(LEFT);
        wm.public.as_mut().unwrap().output_capabilities = vec![
            connector(RIGHT, "pci-b", right),
            connector(LEFT, "pci-a", "DP-2"),
        ];
        let mut h = Harness::inventory_on(1, None, Some(name));
        h.backend = SessionContentFixture::new(&heads).unwrap();
        h.wm = Some(wm);
        let (key, mut peer) = pull_bar(&mut h);
        h.service_on(&heads);
        let outputs = facts(&mut h, key, &mut peer).outputs;
        assert_eq!(outputs.len(), 1);
        assert_eq!(outputs[0].output, content_id(expected), "{name}");
        let other = if expected == LEFT { RIGHT } else { LEFT };
        let wm = h.wm.as_mut().unwrap();
        set_primary(wm, other);
        wm.public.as_mut().unwrap().output_capabilities.clear();
        h.service_on(&heads);
        assert_eq!(
            with_bar(&mut h, key, |bar| bar.placement),
            Placement::On(expected)
        );
    }
}

#[test]
fn an_ambiguous_connector_refuses_the_attempt_in_both_row_orders() {
    let heads = panel_heads();
    for first in [LEFT, RIGHT] {
        let (_root, mut wm) = wm_on_both(first);
        let second = if first == LEFT { RIGHT } else { LEFT };
        wm.public.as_mut().unwrap().output_capabilities = vec![
            connector(first, "pci-a", "DP-2"),
            connector(second, "pci-b", "DP-2"),
        ];
        let mut h = Harness::inventory_on(1, None, Some("DP-2"));
        h.backend = SessionContentFixture::new(&heads).unwrap();
        h.wm = Some(wm);
        let (key, _peer) = pull_bar(&mut h);
        h.service_on(&heads);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        assert!(h.owner.work_area_bands().is_empty());
    }
}

#[test]
fn a_connector_follows_its_published_mirror_group_not_a_staged_layout() {
    let (_root, mut wm) = wm_on_both(LEFT);
    let mut topology = snapshot(RIGHT);
    // Both heads now mirror RIGHT. The first capability still names the
    // output it drove before the change, and the next layout is not public.
    let left = topology.groups.remove(0);
    topology.groups[0].members.extend(left.members);
    let public = wm.public.as_mut().unwrap();
    public.output_authority = Some(LiveOutputAuthorityOwner::new(1, topology).unwrap());
    public.output_capabilities = vec![
        connector(LEFT, "pci-a", "DP-2"),
        connector(RIGHT, "pci-b", "DP-2"),
    ];
    public.output_policy_capabilities = Some(vec![connector(LEFT, "pci-a", "HDMI-A-1")]);
    assert_eq!(wm.published_connector_output("DP-2"), Ok(Some(RIGHT)));
    assert_eq!(wm.published_connector_output("pci-a/DP-2"), Ok(Some(RIGHT)));
    assert_eq!(wm.published_connector_output("HDMI-A-1"), Ok(None));
}

#[test]
fn a_preferred_connector_waits_for_published_placement_even_with_one_available_row() {
    let heads = panel_heads();
    let mut h = Harness::inventory_on(1, None, Some("DP-2"));
    h.backend = SessionContentFixture::new(&heads).unwrap();
    let (key, mut peer) = pull_bar(&mut h);
    h.service_on(&heads[..1]);
    assert!(matches!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::Waiting { since: Some(_) }
    ));

    let (_root, mut wm) = wm_on_both(LEFT);
    wm.public.as_mut().unwrap().output_capabilities = vec![connector(RIGHT, "pci-b", "DP-2")];
    h.wm = Some(wm);
    h.service_on(&heads[..1]);
    assert!(matches!(
        with_bar(&mut h, key, |bar| bar.placement),
        Placement::Waiting { since: Some(_) }
    ));
    h.service_on(&heads);
    assert_eq!(
        facts(&mut h, key, &mut peer).outputs[0].output,
        content_id(RIGHT)
    );
}
