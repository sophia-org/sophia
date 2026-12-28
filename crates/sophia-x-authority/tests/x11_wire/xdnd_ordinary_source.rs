// A motion-driven Xdnd source across the end of its pointer lease. Such a
// source looks for a drop site only at the points of its own grab motion,
// reading the root's XdndProxy only where none of its windows lies, and
// sends XdndDrop only on the ButtonRelease that ends its grab.
//
// The routing follows Session when the pointer leaves the source's scope:
// the motion across the boundary is withheld, the lease the press took is
// released, and the next motion and the release go to the surface under the
// pointer. Each routed event waits for its delivery receipt, which follows
// the recipient's flush and the queueing of every peer copy, so a client
// round trip afterwards orders anything owed before the reply.

const POINTER_SELECTION: u32 = (1 << 2) | (1 << 3) | (1 << 6);
const DRAG_GRAB: u16 = (1 << 3) | (1 << 6);
const PRESS: InputEventKind = InputEventKind::PointerButton {
    button: 0x110,
    pressed: true,
};
const RELEASE: InputEventKind = InputEventKind::PointerButton {
    button: 0x110,
    pressed: false,
};

/// The lease Session took with the press, as the authority confirmed it.
struct PressLease {
    identity: sophia_protocol::ApplicationRouteLeaseIdentity,
    admission: ClientAdmissionContext,
}

impl Fixture {
    fn route_physical(
        &mut self,
        surface: SurfaceId,
        kind: InputEventKind,
        global: (i16, i16),
        local: (i16, i16),
        route_lease: Option<sophia_protocol::ApplicationRouteLeaseIdentity>,
    ) -> AuthorityInputDeliveryOutcome {
        self.serial += 1;
        let id = AuthorityInputDeliveryId::from_raw(self.serial);
        let point = |(x, y): (i16, i16)| Point {
            x: f64::from(x),
            y: f64::from(y),
        };
        self.input
            .send(AuthorityRoutedInput {
                request: RoutedInputRequest {
                    serial: self.serial,
                    seat: SeatId::from_raw(1),
                    device: DeviceId::from_raw(1),
                    time_msec: self.serial,
                    target_surface: surface,
                    global_position: point(global),
                    local_position: point(local),
                    kind,
                },
                route_lease,
                delivery: Some(id),
                mode: AuthorityRoutedInputMode::Deliver,
                origin: AuthorityRoutedInputOrigin::Physical,
                seat_layout: None,
            })
            .unwrap();
        loop {
            let receipt = self
                .deliveries
                .recv_timeout(Duration::from_secs(2))
                .unwrap();
            if receipt.delivery == id {
                return receipt.outcome;
            }
        }
    }

    /// A physical press that takes a route lease, and the lease confirmed.
    fn press_with_lease(&mut self, surface: SurfaceId, at: (i16, i16)) -> PressLease {
        let identity = sophia_protocol::ApplicationRouteLeaseIdentity {
            id: sophia_protocol::ApplicationRouteLeaseId::from_raw(7),
            seat: SeatId::from_raw(1),
            frontend_sequence: 7,
            control_epoch: 1,
        };
        assert_eq!(
            self.route_physical(surface, PRESS, at, at, Some(identity)),
            AuthorityInputDeliveryOutcome::Flushed
        );
        let update = self.leases.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            (update.identity, update.target_surface, update.kind),
            (identity, surface, AuthorityRouteLeaseUpdateKind::Confirmed)
        );
        PressLease {
            identity,
            admission: update.admission,
        }
    }

    /// What Session sends when the pointer leaves the lease's scope.
    fn release_lease(&mut self, lease: &PressLease) {
        self.lease_release
            .send(AuthorityRouteLeaseRelease {
                identity: lease.identity,
                run_start: lease.identity.frontend_sequence,
                admission: lease.admission,
            })
            .unwrap();
        let update = self.leases.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(
            (update.identity, update.kind),
            (lease.identity, AuthorityRouteLeaseUpdateKind::Released)
        );
    }
}

impl Client {
    fn select(&mut self, window: u32, mask: u32) {
        self.send(&change_window_event_mask_request(self.order, window, mask));
        self.barrier();
    }

    /// GrabPointer for a drag: owner_events False, asynchronous, no
    /// confinement. The reply's status.
    fn grab_pointer(&mut self, window: u32, mask: u16) -> u8 {
        let mut grab = vec![26, 0];
        push_u16(&mut grab, self.order, 6);
        push_u32(&mut grab, self.order, window);
        push_u16(&mut grab, self.order, mask);
        grab.extend_from_slice(&[1, 1]);
        for word in [0, 0, 0] {
            push_u32(&mut grab, self.order, word);
        }
        self.send(&grab);
        self.reply()[1]
    }

    /// The root's child at a root point, as the source's lookup asks it.
    fn child_at(&mut self, x: i16, y: i16) -> u32 {
        self.send(&translate_coordinates_request(self.order, ROOT, ROOT, x, y));
        read_u32(self.order, &self.reply()[8..12])
    }

    /// Exactly `expected` presses, releases and motions, as (type, root x,
    /// root y), waited for up to a deadline. Called after the receipts of the
    /// routes that owe them; the round trip then orders any extra before its
    /// reply, so nothing more may follow.
    fn pointer_events(&mut self, expected: usize) -> Vec<(u8, i16, i16)> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let is_pointer = |event: &Vec<u8>| (4..=6).contains(&(event[0] & 0x7f));
        while self.events.iter().filter(|event| is_pointer(event)).count() < expected {
            assert!(
                Instant::now() < deadline,
                "fewer than {expected} pointer events"
            );
            let record = self.record();
            self.events.push(record);
        }
        self.barrier();
        let order = self.order;
        let mut seen = Vec::new();
        self.events.retain(|event| {
            if !is_pointer(event) {
                return true;
            }
            seen.push((
                event[0] & 0x7f,
                read_i16(order, &event[20..22]),
                read_i16(order, &event[22..24]),
            ));
            false
        });
        assert_eq!(seen.len(), expected, "unexpected pointer events: {seen:?}");
        seen
    }
}

#[test]
fn xdnd_motion_driven_source_never_sees_a_point_outside_its_windows() {
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let (w, sw, t1, s1, pt) = (s.w, s.sw, s.t1, s.s1, s.pt);
    s.src.select(w, POINTER_SELECTION);
    s.dst.select(t1, POINTER_SELECTION);

    let lease = s.f.press_with_lease(sw, (10, 10));
    assert_eq!(
        s.src.grab_pointer(w, DRAG_GRAB),
        0,
        "the source's drag grab"
    );
    assert_eq!(
        s.f.route_physical(sw, InputEventKind::PointerMotion, (60, 10), (60, 10), None),
        AuthorityInputDeliveryOutcome::Flushed
    );
    assert_eq!(s.src.pointer_events(2), vec![(4, 10, 10), (6, 60, 10)]);
    assert_eq!(
        s.src.child_at(60, 10),
        w,
        "its own window at the last point it saw"
    );

    // The next point, (310, 10), is another namespace's surface.
    s.f.release_lease(&lease);
    for kind in [InputEventKind::PointerMotion, RELEASE] {
        assert_eq!(
            s.f.route_physical(s1, kind, (310, 10), (10, 10), None),
            AuthorityInputDeliveryOutcome::Flushed
        );
    }
    assert_eq!(s.dst.pointer_events(2), vec![(6, 310, 10), (5, 310, 10)]);
    assert_eq!(
        s.src.pointer_events(0),
        vec![],
        "no motion outside its windows and no release"
    );
    s.src.quiet();
    s.dst.quiet();

    // The drop site was there to find, had a motion led the source to it.
    assert_eq!(s.src.child_at(310, 10), 0);
    assert_eq!(s.src.words(ROOT, a.proxy), Ok(vec![pt]));
    assert_eq!(s.src.words(pt, a.aware), Ok(vec![5]));
    // The lease release ended the gesture, so an Enter sent now opens no drag.
    s.enter();
    s.position(310, 20, a.copy);
    s.src.quiet();
    s.dst.quiet();
}

#[test]
fn xdnd_drag_entered_inside_the_lease_survives_it_but_the_release_goes_elsewhere() {
    let mut s = Scene::new(Duration::from_secs(30));
    let a = s.a;
    let (w, sw, t1, s1) = (s.w, s.sw, s.t1, s.s1);
    s.src.select(w, POINTER_SELECTION);
    s.dst.select(t1, POINTER_SELECTION);

    let lease = s.f.press_with_lease(sw, (10, 10));
    assert_eq!(s.src.grab_pointer(w, DRAG_GRAB), 0);
    // Sent while the gesture holds, without the motion that would lead to Pt.
    s.enter();
    s.f.release_lease(&lease);

    s.position(310, 30, a.copy);
    let ps = Scene::entered(&mut s.dst, a, t1, 310, 30);
    s.dst.message(ps, ps, a.status, [t1, 1, 0, 0, a.copy]);
    s.status_to_source(true);

    assert_eq!(
        s.f.route_physical(s1, RELEASE, (310, 10), (10, 10), None),
        AuthorityInputDeliveryOutcome::Flushed
    );
    assert_eq!(s.dst.pointer_events(1), vec![(5, 310, 10)]);
    assert_eq!(
        s.src.pointer_events(1),
        vec![(4, 10, 10)],
        "the source never sees its gesture end"
    );
    s.src.quiet();
    s.dst.quiet();

    // Accepted, released, and still no Drop: the target holds no permit,
    // whatever time it names, and the source is never asked.
    assert_eq!(s.dst.convert(t1, a.selection, a.plain, a.prop), 0);
    s.dst.send(&convert_selection_request(
        LE,
        t1,
        a.selection,
        a.plain,
        a.prop,
        30,
    ));
    assert_eq!(read_u32(LE, &s.dst.event(31)[20..24]), 0);
    s.src.barrier();
    assert!(s.src.take_event(30).is_none(), "the source is never asked");
    assert_eq!(s.dst.bytes(t1, a.prop), b"");
}
