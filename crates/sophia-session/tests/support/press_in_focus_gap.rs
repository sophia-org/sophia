// A press between Engine's focus and the client's (t469): hover has moved the
// one and the other is still on its way. Included by application_lease_routing.rs,
// whose fixtures it uses.

/// One window under the pointer, and the focus as Engine and as its client has it.
struct FocusGap {
    layout: PersistentLiveLayout,
    scene: sophia_backend_live::LivePresentedInputProjection,
    engine: InputFocusState,
    pointer: SessionPointerPlacement,
    leases: ApplicationRouteLeaseState,
    handoff: PointerFocusHandoffState,
    next: u64,
}

const UNDER_POINTER: SurfaceId = SurfaceId::new(201, 1);
const ELSEWHERE: SurfaceId = SurfaceId::new(202, 1);
const LEFT: u32 = 272;
const RIGHT: u32 = 273;
const GAP: PhysicalInputRoutingMode = PhysicalInputRoutingMode::ControlPlaneOnly;
const FULL: PhysicalInputRoutingMode = PhysicalInputRoutingMode::Full;

impl FocusGap {
    fn new(owner: ClientAdmissionContext, engine_focus: SurfaceId) -> Self {
        let mut layout = PersistentLiveLayout::default();
        let layer = add_surface(&mut layout, UNDER_POINTER, owner, 0);
        let role = sophia_protocol::SurfacePresentationRole::PolicyManaged;
        layout.presentation_roles.insert(UNDER_POINTER, role);
        let mut pointer = SessionPointerPlacement::default();
        pointer.center_on_primary_output(Size {
            width: 100,
            height: 100,
        });
        let mut engine = InputFocusState::new();
        let committed = CommittedSurfaceState {
            surface: engine_focus,
            committed_generation: 1,
            geometry: layer.geometry,
            content: sophia_protocol::SurfaceContentSet::singleton(
                BufferSource::CpuBuffer { handle: 1 },
                Size {
                    width: 100,
                    height: 100,
                },
            ),
            damage: Region::empty(),
        };
        engine.focus_surface(SeatId::from_raw(1), engine_focus, &[committed]);
        Self {
            layout,
            scene: projection(vec![layer]),
            engine,
            pointer,
            leases: ApplicationRouteLeaseState::default(),
            handoff: PointerFocusHandoffState::default(),
            next: 1,
        }
    }

    /// The serials that reached the client, and the focus requests made.
    fn route(
        &mut self,
        events: &[(u64, u32, bool)],
        client_focus: Option<SurfaceId>,
        mode: PhysicalInputRoutingMode,
    ) -> (Vec<u64>, usize) {
        let events = events.iter().map(|&(serial, button, pressed)| {
            event(serial, InputEventKind::PointerButton { button, pressed }, 0.0)
        });
        let (sender, receiver) = sync_channel(8);
        let (releases, _releases) = sync_channel(8);
        let report = route_with_engine_focus(
            events.collect(),
            &self.engine,
            &mut self.leases,
            &mut self.pointer,
            &mut self.next,
            &sender,
            &releases,
            Some(&mut self.handoff),
            client_focus,
            mode,
            (&self.layout, &self.scene),
        );
        let requests = report.policy_inputs.iter();
        let requests = requests.filter(|input| matches!(input, PhysicalPolicyInput::ClickFocus(_)));
        let sent = receiver.try_iter().map(|input| input.request.serial);
        (sent.collect(), requests.count())
    }
}

/// An X client's window and a native one.
fn owners() -> [ClientAdmissionContext; 2] {
    [admission(1, 4), admission(1 << 62, 4)]
}

#[test]
fn a_press_right_after_the_hover_waits_for_the_focus_that_is_on_its_way() {
    for owner in owners() {
        for button in [LEFT, RIGHT] {
            // The release in the gap, and after it.
            let mut gap = FocusGap::new(owner, UNDER_POINTER);
            let click = [(1, button, true), (2, button, false)];
            assert_eq!(gap.route(&click, Some(ELSEWHERE), GAP), (vec![], 0));
            assert_eq!(gap.route(&[], Some(UNDER_POINTER), FULL), (vec![1, 2], 0));

            let mut gap = FocusGap::new(owner, UNDER_POINTER);
            assert_eq!(gap.route(&click[..1], None, GAP), (vec![], 0));
            let sent = gap.route(&click[1..], Some(UNDER_POINTER), FULL);
            assert_eq!(sent, (vec![1, 2], 0));
        }
    }
}

#[test]
fn a_press_in_the_gap_asks_for_a_focus_only_if_none_is_on_its_way_there() {
    for owner in owners() {
        let mut gap = FocusGap::new(owner, ELSEWHERE);
        let left = [(1, LEFT, true), (2, LEFT, false)];
        assert_eq!(gap.route(&left, None, GAP), (vec![], 1));
        assert_eq!(gap.route(&[], Some(UNDER_POINTER), FULL), (vec![1, 2], 0));

        // Another button never asks. Its click is dropped whole.
        let mut gap = FocusGap::new(owner, ELSEWHERE);
        assert_eq!(gap.route(&[(1, RIGHT, true)], None, GAP), (vec![], 0));
        assert_eq!(gap.handoff.target(), None);
        let rest = [(2, RIGHT, false), (3, RIGHT, true)];
        let sent = gap.route(&rest, Some(UNDER_POINTER), FULL);
        assert_eq!(sent, (vec![3], 0));
    }
}

/// The client still has its focus while Engine's is elsewhere already, or
/// chrome lies over it, or no window is there: nothing is sent or kept, and
/// the release that comes after the gap is not sent alone.
#[test]
fn a_press_in_the_gap_that_cannot_wait_is_dropped_whole() {
    for owner in owners() {
        for button in [LEFT, RIGHT] {
            let mut leaving = FocusGap::new(owner, ELSEWHERE);
            let mut covered = FocusGap::new(owner, UNDER_POINTER);
            covered.scene.chrome_occlusion = Some(covered.scene.layers[0].geometry);
            let mut nothing = FocusGap::new(owner, UNDER_POINTER);
            nothing.scene.layers[0].geometry.x = 500;
            for (gap, focus) in [
                (&mut leaving, Some(UNDER_POINTER)),
                (&mut covered, None),
                (&mut nothing, None),
            ] {
                assert_eq!(gap.route(&[(1, button, true)], focus, GAP), (vec![], 0));
                assert_eq!(gap.handoff.target(), None);
                gap.scene = projection(vec![gap.scene.layers[0].clone()]);
                gap.scene.layers[0].geometry.x = 0;
                let rest = [(2, button, false), (3, button, true)];
                let sent = gap.route(&rest, Some(UNDER_POINTER), FULL);
                assert_eq!(sent, (vec![3], 0));
            }
        }
    }
}

#[test]
fn a_press_that_waits_in_the_gap_is_not_delivered_after_a_new_epoch() {
    for owner in owners() {
        let mut gap = FocusGap::new(owner, UNDER_POINTER);
        assert_eq!(gap.route(&[(1, LEFT, true)], None, GAP), (vec![], 0));
        assert_eq!(gap.handoff.target(), Some(UNDER_POINTER));
        // What an epoch change and a lock do to it.
        gap.handoff.clear();
        let rest = [(2, LEFT, false), (3, LEFT, true)];
        let sent = gap.route(&rest, Some(UNDER_POINTER), FULL);
        assert_eq!(sent, (vec![3], 0));
    }
}

#[test]
fn a_closed_mode_takes_no_press_and_the_gap_does_not_open_it() {
    use PhysicalInputRoutingMode::{CursorOnly, ShortcutsOnly, Suppressed};
    for owner in owners() {
        for mode in [CursorOnly, ShortcutsOnly, Suppressed] {
            let mut gap = FocusGap::new(owner, UNDER_POINTER);
            assert_eq!(gap.route(&[(1, LEFT, true)], None, mode), (vec![], 0));
            assert_eq!(gap.handoff.target(), None, "{mode:?}");
        }
    }
    for (mode, moving) in [
        (FULL, GAP),
        (GAP, GAP),
        (ShortcutsOnly, GAP),
        (CursorOnly, CursorOnly),
        (Suppressed, Suppressed),
    ] {
        assert_eq!(routing_mode_while_focus_moves(mode), moving);
    }
}

/// Hover's focus can move just after the press went out.
#[test]
fn a_release_in_the_gap_reaches_the_client_that_has_the_press() {
    let native = admission(1 << 62, 4);
    let mut gap = FocusGap::new(native, UNDER_POINTER);
    let press = [(1, LEFT, true)];
    assert_eq!(gap.route(&press, Some(UNDER_POINTER), FULL), (vec![1], 0));
    let rest = [(2, RIGHT, true), (3, LEFT, false)];
    assert_eq!(gap.route(&rest, Some(ELSEWHERE), GAP), (vec![3], 0));
}
