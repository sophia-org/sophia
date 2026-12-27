//! A private control whose client has left, or does not have the surface it
//! names, is answered, touches no other client, and leaves the service
//! running (t465).

use super::private_control_effect_groups::command;
use super::private_control_peers::{peer_window, submit_focus};
use super::private_maintenance_scheduler::MaintainedService;
use super::*;

const UNKNOWN: SurfaceId = SurfaceId::new(999, 1);
const WAIT: Duration = Duration::from_secs(5);

struct Focused {
    service: MaintainedService,
    client: UnixStream,
    surface: SurfaceId,
    source: Arc<PrivateControlClientSource>,
}

/// A service whose first client has the focus and has read its events.
fn focused() -> Focused {
    let service = MaintainedService::launch_distinct_for(64);
    service.access.await_ready(Duration::from_secs(15)).unwrap();
    let (client, surface, source) = peer_window(&service);
    submit_focus(&service, &source, surface, 1);
    answered(
        &service,
        source.endpoint.client,
        AuthorityControlOutcome::Delivered,
    );
    Focused {
        service,
        client,
        surface,
        source,
    }
    .settled()
}

fn submit(
    service: &MaintainedService,
    client: AuthorityClientId,
    command: AuthorityControlCommand,
) {
    let owner = service.owner.clone();
    service
        .access
        .control_producer(&owner.lease())
        .unwrap()
        .submit(
            &owner.lease(),
            AuthorityClientControlCommand { client, command },
        )
        .unwrap();
}

/// Whether it was accepted: the client may already be gone.
fn submit_if_connected(
    service: &MaintainedService,
    client: AuthorityClientId,
    command: AuthorityControlCommand,
) -> bool {
    let lease = service.owner.lease();
    let control = service.access.control_producer(&lease).unwrap();
    control
        .submit(&lease, AuthorityClientControlCommand { client, command })
        .is_ok()
}

fn answered(
    service: &MaintainedService,
    client: AuthorityClientId,
    outcome: AuthorityControlOutcome,
) -> AuthorityControlAck {
    let ack = service.acks.recv_timeout(WAIT).expect("an acknowledgement");
    assert_eq!((ack.client, ack.acknowledgement.outcome), (client, outcome));
    ack.acknowledgement
}

impl Focused {
    /// Reads what the focused client has been sent so far.
    fn settled(mut self) -> Self {
        self.client
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        while std::io::Read::read(&mut self.client, &mut [0; 4096]).is_ok_and(|read| read > 0) {}
        self
    }

    /// Answered as unknown, once, with nothing done to the focused client.
    fn refused(&mut self, client: AuthorityClientId, sent: AuthorityControlCommand) {
        let ack = answered(
            &self.service,
            client,
            AuthorityControlOutcome::UnknownSurface,
        );
        assert_eq!(ack, unknown(sent));
        self.undisturbed();
        assert!(self.service.acks.try_recv().is_err());
    }

    /// Stops the router at the first client's focus, with `sent` accepted and
    /// waiting behind it, until the answer is dropped.
    fn hold_router_before(
        &self,
        client: AuthorityClientId,
        sent: AuthorityControlCommand,
    ) -> std::sync::MutexGuard<'_, Option<XServerFrontendSurfaceRoute>> {
        // Taken first: the service thread hands it out, and that thread is
        // about to wait for the lock below.
        let lease = self.service.owner.lease();
        let control = self.service.access.control_producer(&lease).unwrap();
        let held = self.service.registry.focused_surface.lock().unwrap();
        let first = AuthorityControlCommand::FocusSurface {
            transaction: TransactionId::from_raw(2),
            surface: self.surface,
        };
        for (client, command) in [(self.source.endpoint.client, first), (client, sent)] {
            control
                .submit(&lease, AuthorityClientControlCommand { client, command })
                .unwrap();
        }
        held
    }

    /// The two answers owed after the router is let go. The router gives one
    /// and the first client's writer may give the other, so order is open.
    fn both_answered(
        &self,
        client: AuthorityClientId,
        sent: AuthorityControlCommand,
        outcome: AuthorityControlOutcome,
    ) {
        let mut acks: Vec<_> = (0..2)
            .map(|_| self.service.acks.recv_timeout(WAIT).unwrap())
            .collect();
        acks.sort_by_key(|ack| ack.acknowledgement.transaction != TransactionId::from_raw(2));
        assert_eq!(
            (acks[0].client, acks[0].acknowledgement.outcome),
            (
                self.source.endpoint.client,
                AuthorityControlOutcome::Delivered
            )
        );
        assert_eq!(
            (acks[1].client, acks[1].acknowledgement),
            (client, answer(sent, outcome))
        );
    }

    fn undisturbed(&mut self) {
        let focus = *self.service.registry.focused_surface.lock().unwrap();
        assert_eq!(
            focus.map(|focus| focus.client),
            Some(self.source.endpoint.client)
        );
        let read = std::io::Read::read(&mut self.client, &mut [0; 4096]);
        assert_eq!(
            read.map_err(|error| error.kind()),
            Err(std::io::ErrorKind::WouldBlock),
            "connected, and sent nothing"
        );
    }

    /// The service still routes, for both clients, and holds no credit.
    fn goes_on(mut self, second: &mut UnixStream, window: u32) {
        self.routes_on(second, window);
        let completion = self.service.registry.control_completion().unwrap();
        waited_for_value(|| (completion.outstanding() == Some(0)).then_some(()))
            .expect("every control's record is retired");
    }

    fn routes_on(&mut self, second: &mut UnixStream, window: u32) {
        submit_focus(&self.service, &self.source, self.surface, 3);
        answered(
            &self.service,
            self.source.endpoint.client,
            AuthorityControlOutcome::Delivered,
        );
        self.undisturbed();
        let (surface, _) = selecting_window(second, &self.service.transactions, window, 1 << 21);
        let client = self
            .service
            .registry
            .surface_route_observation(surface)
            .unwrap()
            .unwrap()
            .client;
        let focus = AuthorityControlCommand::FocusSurface {
            transaction: TransactionId::from_raw(4),
            surface,
        };
        submit(&self.service, client, focus);
        answered(&self.service, client, AuthorityControlOutcome::Delivered);
        assert!(self.service.closed.try_recv().is_err());
    }
}

fn unknown(sent: AuthorityControlCommand) -> AuthorityControlAck {
    answer(sent, AuthorityControlOutcome::UnknownSurface)
}

fn answer(sent: AuthorityControlCommand, outcome: AuthorityControlOutcome) -> AuthorityControlAck {
    AuthorityControlAck {
        kind: sent.kind(),
        transaction: sent.transaction(),
        surface: sent.surface(),
        outcome,
    }
}

/// The connection that is not the focused one, once it is registered.
fn second_client(focused: &Focused) -> AuthorityClientId {
    let first = focused.source.endpoint.client;
    waited_for_value(|| {
        let clients = focused.service.registry.clients.lock().unwrap();
        clients.keys().copied().find(|client| *client != first)
    })
    .expect("the second client is registered")
}

fn window_of(source: &PrivateControlClientSource, surface: SurfaceId) -> u32 {
    let window = source.tables.windows.lock().unwrap()[&surface];
    u32::try_from(window.local.raw()).unwrap()
}

const KINDS: [AuthorityControlKind; 4] = [
    AuthorityControlKind::ClearFocus,
    AuthorityControlKind::FocusSurface,
    AuthorityControlKind::CloseSurface,
    AuthorityControlKind::ConfigureSurface,
];

#[test]
fn a_surface_that_never_existed_is_answered_before_the_control_source_is_set() {
    let mut focused = focused();
    let (arrived, stopped) = sync_channel(1);
    let (resume, resumed) = sync_channel(1);
    *focused
        .service
        .registry
        .before_control_source
        .lock()
        .unwrap() = Some((arrived, resumed));
    let path = focused.service.path.clone();
    let connecting = std::thread::spawn(move || {
        let mut client = connect_private_client(&path);
        let base = handshake_ids(&mut client);
        (client, base)
    });
    stopped
        .recv_timeout(WAIT)
        .expect("the connection stops in the gap");
    let client = second_client(&focused);
    for kind in KINDS {
        let sent = command(kind, UNKNOWN);
        submit(&focused.service, client, sent);
        focused.refused(client, sent);
    }
    resume.send(()).expect("the connection is still in the gap");
    let (mut second, base) = connecting.join().unwrap();
    focused.goes_on(&mut second, base | 0x0a01);
}

#[test]
fn a_surface_that_never_existed_is_answered_after_the_control_source_is_set() {
    let mut focused = focused();
    let (mut second, surface, source) = peer_window(&focused.service);
    let (client, window) = (source.endpoint.client, window_of(&source, surface));
    for kind in KINDS {
        let sent = command(kind, UNKNOWN);
        submit(&focused.service, client, sent);
        focused.refused(client, sent);
    }
    focused.goes_on(&mut second, window + 0x10);
}

#[test]
fn a_surface_destroyed_while_its_control_waits_is_answered() {
    for kind in KINDS {
        let mut focused = focused();
        let (mut second, surface, source) = peer_window(&focused.service);
        let (client, window) = (source.endpoint.client, window_of(&source, surface));
        let sent = command(kind, surface);
        {
            let held = focused.hold_router_before(client, sent);
            let mut destroy = vec![4, 0, 2, 0];
            destroy.extend_from_slice(&window.to_le_bytes());
            std::io::Write::write_all(&mut second, &destroy).unwrap();
            waited_for_value(|| {
                let windows = source.tables.windows.lock().unwrap();
                (!windows.contains_key(&surface)).then_some(())
            })
            .expect("the surface is gone while the control waits");
            drop(held);
        }
        focused.both_answered(client, sent, AuthorityControlOutcome::UnknownSurface);
        focused.undisturbed();
        focused.goes_on(&mut second, window + 0x10);
    }
}

#[test]
fn an_unknown_surface_stays_owed_while_the_acknowledgements_are_full() {
    let mut focused = focused();
    let (mut second, surface, source) = peer_window(&focused.service);
    let (client, window) = (source.endpoint.client, window_of(&source, surface));
    let sent = command(AuthorityControlKind::ClearFocus, UNKNOWN);
    let answer = AuthorityClientControlAck {
        client,
        acknowledgement: unknown(sent),
    };
    let filler = AuthorityClientControlAck {
        client: focused.source.endpoint.client,
        ..answer
    };
    let sender = &focused.service.registry.acknowledgement_sender;
    let filled = (0..4096)
        .take_while(|_| sender.try_send(filler).is_ok())
        .count();
    assert!(filled < 4096);
    submit(&focused.service, client, sent);
    let completion = focused.service.registry.control_completion().unwrap();
    waited_for_value(|| (completion.owed() == Some(1)).then_some(())).expect("the answer is owed");
    focused.undisturbed();
    for _ in 0..filled {
        assert_eq!(focused.service.acks.recv_timeout(WAIT).unwrap(), filler);
    }
    let mut published = Vec::new();
    let _ = completion.publish_owed_with(|owed| {
        published.push(*owed);
        ControlPublication::Delivered
    });
    assert_eq!(published, [answer]);
    focused.goes_on(&mut second, window + 0x10);
}

const ALL_KINDS: [AuthorityControlKind; 9] = [
    AuthorityControlKind::PublishMetadataRule,
    AuthorityControlKind::AdmitSurface,
    AuthorityControlKind::ConfigureSurface,
    AuthorityControlKind::SetPresentationState,
    AuthorityControlKind::RestorePresentationState,
    AuthorityControlKind::FocusSurface,
    AuthorityControlKind::ClearFocus,
    AuthorityControlKind::CloseSurface,
    AuthorityControlKind::WithdrawSurface,
];

fn writer_stopped(service: &MaintainedService, client: AuthorityClientId) {
    waited_for_value(|| (!service.registry.control_writer_present(client)).then_some(()))
        .expect("the client's control writer stops");
}

fn connection_ended(source: &PrivateControlClientSource) {
    waited_for_value(|| source.teardown.lock().unwrap().finished.then_some(()))
        .expect("the client's connection ends");
}

/// A client that connects after another has left.
fn successor(service: &MaintainedService) -> (UnixStream, u32) {
    let mut client = connect_private_client(&service.path);
    let base = handshake_ids(&mut client);
    (client, base | 0x0a01)
}

#[test]
fn a_client_that_leaves_while_its_control_waits_is_answered_as_gone() {
    for kind in ALL_KINDS {
        let mut focused = focused();
        let (second, surface, source) = peer_window(&focused.service);
        let client = source.endpoint.client;
        drop(source);
        let sent = command(kind, surface);
        let held = focused.hold_router_before(client, sent);
        drop(second);
        writer_stopped(&focused.service, client);
        drop(held);
        focused.both_answered(client, sent, AuthorityControlOutcome::ClientGone);
        focused.undisturbed();
        let (mut third, window) = successor(&focused.service);
        focused.goes_on(&mut third, window);
    }
}

/// A departed client stays the focused one until no client is connected.
#[test]
fn a_focus_moves_on_after_the_focused_client_has_left() {
    for kind in [
        AuthorityControlKind::FocusSurface,
        AuthorityControlKind::ClearFocus,
    ] {
        let Focused {
            service,
            client: first,
            source: left,
            ..
        } = focused();
        let (second, surface, source) = peer_window(&service);
        let client = source.endpoint.client;
        drop(first);
        connection_ended(&left);
        let sent = command(kind, surface);
        submit(&service, client, sent);
        let ack = answered(&service, client, AuthorityControlOutcome::Delivered);
        assert_eq!(ack, answer(sent, AuthorityControlOutcome::Delivered));
        let focus = *service.registry.focused_surface.lock().unwrap();
        assert_eq!(
            focus.map(|focus| focus.client),
            (kind == AuthorityControlKind::FocusSurface).then_some(client)
        );
        submit_focus(&service, &source, surface, 5);
        answered(&service, client, AuthorityControlOutcome::Delivered);
        let next = Focused {
            service,
            client: second,
            surface,
            source,
        };
        let (mut third, window) = successor(&next.service);
        next.settled().goes_on(&mut third, window);
    }
}

/// The disconnect meets the control at every point of its life: waiting,
/// being routed, with the writer, or answered.
#[test]
fn a_control_that_races_its_clients_disconnect_is_answered_at_most_once() {
    let mut focused = focused();
    let mut answers = BTreeMap::new();
    let mut accepted = 0;
    let rounds = 60_u64;
    for round in 0..rounds {
        let (second, surface, source) = peer_window(&focused.service);
        let client = source.endpoint.client;
        let transaction = TransactionId::from_raw(1000 + round);
        let sent = if round % 2 == 0 {
            AuthorityControlCommand::CloseSurface {
                transaction,
                surface,
            }
        } else {
            AuthorityControlCommand::ConfigureSurface {
                transaction,
                surface,
                geometry: Rect {
                    x: 1,
                    y: 1,
                    width: 20,
                    height: 20,
                },
            }
        };
        let leaving = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_micros(round * 20));
            drop(second);
        });
        accepted += usize::from(submit_if_connected(&focused.service, client, sent));
        leaving.join().unwrap();
        writer_stopped(&focused.service, client);
        connection_ended(&source);
        while let Ok(ack) = focused.service.acks.try_recv() {
            answers
                .entry(ack.acknowledgement.transaction)
                .or_insert_with(Vec::new)
                .push(ack.acknowledgement.outcome);
        }
    }
    while let Ok(ack) = focused
        .service
        .acks
        .recv_timeout(Duration::from_millis(300))
    {
        answers
            .entry(ack.acknowledgement.transaction)
            .or_insert_with(Vec::new)
            .push(ack.acknowledgement.outcome);
    }
    assert!(
        answers.values().all(|outcomes| outcomes.len() == 1),
        "{answers:?}"
    );
    // What was not answered had reached the client's writer, and is held as
    // abandoned until its cleanup.
    let completion = focused.service.registry.control_completion().unwrap();
    assert_eq!(completion.outstanding(), Some(accepted - answers.len()));
    focused.undisturbed();
    let (mut third, window) = successor(&focused.service);
    focused.routes_on(&mut third, window);
}

/// With a writer still expected, routing begins and only the send finds that
/// nobody receives. With none, routing does not begin.
#[test]
fn a_control_whose_queue_or_writer_is_gone_is_answered_as_gone() {
    for writer_expected in [true, false] {
        closed_queue(writer_expected);
    }
}

fn closed_queue(writer_expected: bool) {
    let (mut runner, owner, registration, channels, acks, _deliveries) = prepared_runner_fixture();
    let _source = fixture_control_source(&runner, &registration);
    let lease = owner.lease();
    let client = AuthorityClientId::from_raw(9000);
    let sent = configure(client, SurfaceId::new(9000, 1), 97100);
    let control = runner.control_producer(&lease).unwrap();
    control.submit(&lease, sent).unwrap();
    drop(channels);
    if !writer_expected {
        assert!(runner.frontend().completion.cancel_expected_writer(client));
    }
    let progress = runner.service_turn(&lease).expect("the service goes on");
    assert_eq!(progress.routed, 1, "{progress:?}");
    assert_eq!(
        acks.try_iter().collect::<Vec<_>>(),
        [AuthorityClientControlAck {
            client,
            acknowledgement: answer(sent.command, AuthorityControlOutcome::ClientGone),
        }]
    );
    assert_eq!(runner.frontend().completion.outstanding(), Some(0));
    drop(registration);
    drop((runner.shutdown(), owner));
}
