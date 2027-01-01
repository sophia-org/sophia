//! t385: an opening reserved for a picker that a full queue or an unfinished
//! close has kept from being sent. It must end like a request nobody collected.
use super::*;

/// What keeps the opening from reaching the picker.
#[derive(Clone, Copy, Debug)]
enum Hold {
    Queue,
    Close,
}

struct Deferred {
    h: Harness,
    key: ComponentConnectionKey,
    peer: ShellConnection,
    /// An image the picker has not handed back keeps its close unfinished.
    lease: Option<ContentResourceLease>,
    /// The opening in use before the deferred one, if any.
    before: Option<u64>,
}

fn poll(peer: &mut ShellConnection) {
    peer.poll_io().unwrap();
    while peer.take_native_launcher_observation().unwrap().is_some() {}
}

/// Fill the real transport queue while the picker reads nothing.
pub(super) fn fill(h: &mut Harness, key: ComponentConnectionKey) {
    let filler = ShellContentRecord::ResourceStatus(ContentResourceStatus {
        grant: key.grant,
        resource: ContentResourceId {
            id: 99,
            generation: 1,
        },
        status: 3,
        reason: ContentReason::Stale as u16,
        next_ordinal: 0,
        admitted_bytes: 0,
    });
    h.owner
        .with_service(key, |_, t| {
            for count in 0..4096 {
                match t.send_content_record(TransactionId::from_raw(99), &filler) {
                    Ok(()) => t.poll_io().unwrap(),
                    Err(sophia_runtime::ShellTransportError::ContentQueueSaturated) => {
                        assert!(count > 0);
                        return;
                    }
                    Err(error) => panic!("unexpected pressure failure: {error}"),
                }
            }
            panic!("queue did not fill");
        })
        .unwrap();
}

/// Connect a picker and service it until it holds its catalog. Any request is
/// set aside, since the same visit would otherwise publish both.
fn ready(h: &mut Harness) -> (ComponentConnectionKey, ShellConnection) {
    let request = h.catalog.set_aside_open_request();
    let (key, mut peer) = wire::connect(&mut h.owner, 1);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !h.catalog.catalog_ready(key.grant) {
        turn(h, ComponentPresentation::Active);
        poll(&mut peer);
        assert!(Instant::now() < deadline, "catalog not published");
    }
    h.catalog.restore_open_request(request);
    (key, peer)
}

impl Deferred {
    fn holding(hold: Hold) -> Self {
        let mut h = picker();
        let (key, mut peer) = ready(&mut h);
        let (mut lease, mut before) = (None, None);
        match hold {
            Hold::Queue => fill(&mut h, key),
            Hold::Close => {
                assert!(h.catalog.queue_open(output().id));
                let id = open(&mut h, key, &mut peer);
                lease = Some(draw(&mut h, key, &mut peer, id));
                before = Some(id);
                h.owner
                    .with_service(key, |service, t| {
                        let ShellComponentService::Launcher { content, .. } = service else {
                            panic!("launcher")
                        };
                        let (opening, _) = t.native_launcher_state().unwrap();
                        content
                            .begin_close(
                                t,
                                opening,
                                TransactionId::from_raw(90),
                                ContentReason::Cancelled,
                            )
                            .unwrap();
                    })
                    .unwrap();
                // The close ends the first request, so a second is accepted.
                turn(&mut h, ComponentPresentation::Active);
            }
        }
        Self {
            h,
            key,
            peer,
            lease,
            before,
        }
    }

    fn fresh(hold: Hold) -> Self {
        let mut held = Self::holding(hold);
        assert!(held.h.catalog.queue_open(output().id));
        held.deferred()
    }

    /// The same request, deferred by the picker that replaced a lost one.
    fn retried() -> Self {
        let mut h = picker();
        let (key, mut peer) = ready(&mut h);
        assert!(h.catalog.queue_open(output().id));
        open(&mut h, key, &mut peer);
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
        let (key, peer) = ready(&mut h);
        fill(&mut h, key);
        Self {
            h,
            key,
            peer,
            lease: None,
            before: None,
        }
        .deferred()
    }

    fn deferred(mut self) -> Self {
        for _ in 0..3 {
            self.turn(ComponentPresentation::Active);
            assert!(self.h.catalog.open_request_deferred());
            assert!(self.unsent());
        }
        self
    }

    /// One visit in which the picker reads nothing.
    fn turn(&mut self, presentation: ComponentPresentation) {
        turn(&mut self.h, presentation);
    }

    /// Hand back the image, so an unfinished close can settle.
    fn release(&mut self) {
        if self.lease.take().is_some() {
            self.peer
                .enqueue_content_tracked(
                    TransactionId::from_raw(91),
                    &ShellContentRecord::ResourceRetire(ContentResourceRetire {
                        grant: self.key.grant,
                        resource: RESOURCE,
                    }),
                )
                .unwrap();
        }
    }

    fn unsent(&mut self) -> bool {
        let now = opening(&mut self.h, self.key);
        now.is_none() || now == self.before
    }

    /// Let the picker catch up, then prove the ended request never arrives and
    /// the next one does.
    fn never_sent_then_next_works(mut self) {
        self.release();
        for _ in 0..200 {
            self.turn(ComponentPresentation::Active);
            poll(&mut self.peer);
            assert!(self.unsent(), "an ended request reached the picker");
        }
        self.next_works();
    }

    fn next_works(mut self) {
        assert!(self.h.catalog.queue_open(output().id));
        self.sent();
    }

    /// Release what holds the opening and wait for the picker to be told.
    fn sent(mut self) {
        self.release();
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.unsent() {
            self.turn(ComponentPresentation::Active);
            poll(&mut self.peer);
            assert!(Instant::now() < deadline, "opening not published");
        }
        let mut failures = Vec::new();
        self.h.catalog.stop(&mut self.h.launches, &mut failures);
        assert!(failures.is_empty(), "{failures:?}");
    }
}

/// `trail` also proves one outcome for each accepted request.
fn statuses(rows: &[String]) -> Vec<&str> {
    trail(rows)
        .into_iter()
        .map(|row| {
            row.split(' ')
                .next()
                .unwrap()
                .strip_prefix("status=open_")
                .unwrap()
        })
        .collect()
}

/// Run one scenario with each hold and compare what follows the deferral.
fn check_fresh(rows: Option<Vec<String>>, expected: &[&str]) {
    let Some(rows) = rows else { return };
    let mut all: Vec<&str> = Vec::new();
    all.extend(["requested"].iter().chain(expected));
    // The close case opens and closes one picker first.
    all.extend(
        ["requested", "sent", "dropped", "requested"]
            .iter()
            .chain(expected),
    );
    assert_eq!(statuses(&rows), all, "{rows:?}");
}

const HOLDS: [Hold; 2] = [Hold::Queue, Hold::Close];

#[test]
fn a_deferred_opening_expires_on_time() {
    let rows = records(|| {
        for hold in HOLDS {
            let mut d = Deferred::fresh(hold);
            d.h.catalog.age_open_request(Duration::from_secs(5));
            d.turn(ComponentPresentation::Active);
            d.never_sent_then_next_works();
        }
    });
    check_fresh(rows, &["expired", "requested", "sent", "dropped"]);
}

#[test]
fn a_lock_ends_a_deferred_opening() {
    let rows = records(|| {
        for hold in HOLDS {
            let mut d = Deferred::fresh(hold);
            d.turn(ComponentPresentation::Covered);
            d.never_sent_then_next_works();
        }
    });
    check_fresh(rows, &["dropped", "requested", "sent", "dropped"]);
}

#[test]
fn a_fresh_deferred_opening_waits_out_a_hotplug() {
    let rows = records(|| {
        for hold in HOLDS {
            let mut d = Deferred::fresh(hold);
            for _ in 0..3 {
                d.turn(ComponentPresentation::Draining);
            }
            d.sent();
        }
    });
    check_fresh(rows, &["sent", "dropped"]);
}

#[test]
fn a_hotplug_does_not_extend_the_deadline() {
    let rows = records(|| {
        for hold in HOLDS {
            let mut d = Deferred::fresh(hold);
            d.turn(ComponentPresentation::Draining);
            d.h.catalog.age_open_request(Duration::from_secs(5));
            d.turn(ComponentPresentation::Draining);
            d.never_sent_then_next_works();
        }
    });
    check_fresh(rows, &["expired", "requested", "sent", "dropped"]);
}

/// Service the picker once from after the checks that start a visit.
fn late_visit(d: &mut Deferred) {
    let h = &mut d.h;
    h.owner
        .with_service(d.key, |service, t| {
            let ShellComponentService::Launcher { content, .. } = service else {
                panic!("launcher")
            };
            let bounds = crate::live_session::wm_output_bounds(&[output()]);
            h.catalog
                .service_open_content(
                    content,
                    t,
                    h.backend.runtime_mut(),
                    &LiveProductionCpuScene::new(output().size),
                    None,
                    &[output()],
                    &bounds,
                    bounds[0].1,
                    &mut "",
                )
                .unwrap();
        })
        .unwrap();
}

#[test]
fn a_deadline_passed_within_a_visit_stops_publication() {
    let Some(rows) = records(|| {
        for late in [false, true] {
            let mut d = Deferred::fresh(Hold::Queue);
            // Make room first, so only the deadline can stop publication.
            for _ in 0..200 {
                d.h.owner
                    .with_service(d.key, |_, t| {
                        t.service_owner_turn().unwrap();
                        t.poll_io().unwrap();
                    })
                    .unwrap();
                poll(&mut d.peer);
            }
            if late {
                d.h.catalog.age_open_request(Duration::from_secs(5));
            }
            late_visit(&mut d);
            assert_eq!(d.unsent(), late, "one visit publishes unless it is late");
            if late {
                d.never_sent_then_next_works();
            } else {
                d.sent();
            }
        }
    }) else {
        return;
    };
    assert_eq!(
        statuses(&rows),
        [
            "requested",
            "sent",
            "dropped",
            "requested",
            "expired",
            "requested",
            "sent",
            "dropped"
        ],
        "{rows:?}"
    );
}

#[test]
fn a_deferred_retry_keeps_every_limit() {
    let Some(rows) = records(|| {
        let mut d = Deferred::retried();
        d.h.catalog.age_open_request(Duration::from_secs(10));
        d.turn(ComponentPresentation::Active);
        d.never_sent_then_next_works();
        for ending in [
            ComponentPresentation::Covered,
            ComponentPresentation::Draining,
        ] {
            let mut d = Deferred::retried();
            d.turn(ending);
            d.never_sent_then_next_works();
        }
    }) else {
        return;
    };
    let mut all = Vec::new();
    for ending in ["expired", "dropped", "dropped"] {
        all.extend(["requested", "sent", "retried", ending]);
        all.extend(["requested", "sent", "dropped"]);
    }
    assert_eq!(statuses(&rows), all, "{rows:?}");
}

#[test]
fn losing_a_picker_with_a_deferred_opening_spends_the_retry() {
    let Some(rows) = records(|| {
        let Deferred {
            mut h, key, peer, ..
        } = Deferred::fresh(Hold::Queue);
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
        let (key, peer) = ready(&mut h);
        fill(&mut h, key);
        turn(&mut h, ComponentPresentation::Active);
        assert!(h.catalog.open_request_deferred());
        drop(peer);
        h.service_until_revoked(key);
        turn(&mut h, ComponentPresentation::Active);
        assert_closed_replacement(&mut h);
    }) else {
        return;
    };
    assert_eq!(
        statuses(&rows),
        ["requested", "retried", "dropped"],
        "{rows:?}"
    );
}

#[test]
fn a_picker_that_keeps_a_closed_image_is_replaced() {
    let Some(rows) = records(|| {
        let Deferred {
            mut h,
            key,
            peer,
            lease,
            ..
        } = Deferred::fresh(Hold::Close);
        let age = |h: &mut Harness, seconds| {
            h.owner
                .with_service(key, |service, _| {
                    let ShellComponentService::Launcher { content, .. } = service else {
                        panic!("launcher")
                    };
                    content.age_close(Duration::from_secs(seconds));
                })
                .unwrap();
            turn(h, ComponentPresentation::Active);
        };
        // Real time passes too, so stay well below the limit first.
        age(&mut h, 2);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Connected
        );
        age(&mut h, 3);
        assert_eq!(
            h.owner.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
        // The press that waited goes to the replacement.
        drop((peer, lease));
        turn(&mut h, ComponentPresentation::Active);
        let (key, mut peer) = wire::connect(&mut h.owner, 1);
        let id = open(&mut h, key, &mut peer);
        let _lease = show(&mut h, key, &mut peer, id);
        turn(&mut h, ComponentPresentation::Active);
    }) else {
        return;
    };
    assert!(
        rows.iter()
            .any(|row| row.ends_with("stage=close cause=close_unfinished")),
        "{rows:?}"
    );
    assert_eq!(
        statuses(&rows),
        [
            "requested",
            "sent",
            "dropped",
            "requested",
            "retried",
            "sent",
            "presented"
        ],
        "{rows:?}"
    );
}

/// Even after the launcher returns its last image, a revision 19 source
/// remains bound to the old topology. Replace it before sending new facts.
#[cfg(feature = "experimental-output-bindings")]
#[test]
fn a_closed_launcher_is_replaced_at_the_next_topology_pause() {
    let mut held = Deferred::holding(Hold::Close);
    held.release();
    let Deferred {
        mut h,
        key,
        mut peer,
        ..
    } = held;
    let opening = h
        .owner
        .with_service(key, |_, t| t.native_launcher_closed_opening().unwrap())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        turn(&mut h, ComponentPresentation::Active);
        poll(&mut peer);
        if h.owner
            .with_service(key, |_, t| t.closed_native_owners_settled(opening).unwrap())
            .unwrap()
        {
            break;
        }
        assert!(Instant::now() < deadline, "launcher did not close");
    }
    let (bar, _panel) = wire::connect(&mut h.owner, 0);
    super::super::output_pause::select(&mut h, bar);
    h.owner.pause_presentation(true).unwrap();
    assert_eq!(h.owner.output_pause, Some(bar));
    assert_ne!(
        h.owner.processes.phase(key).ok(),
        Some(ComponentConnectionPhase::Connected),
        "a closed launcher cannot receive new topology facts"
    );
    h.owner.set_presentation_available(true).unwrap();
    assert!(h.owner.with_service(key, |_, _| ()).is_err());
}
