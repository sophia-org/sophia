//! A private control that names a surface its client does not have is
//! answered, touches no other client, and leaves the service running (t465).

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
    let service = MaintainedService::launch_distinct();
    service.access.await_ready(Duration::from_secs(15)).unwrap();
    let (mut client, surface, source) = peer_window(&service);
    submit_focus(&service, &source, surface, 1);
    answered(
        &service,
        source.endpoint.client,
        AuthorityControlOutcome::Delivered,
    );
    client
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    while std::io::Read::read(&mut client, &mut [0; 4096]).is_ok_and(|read| read > 0) {}
    Focused {
        service,
        client,
        surface,
        source,
    }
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
        let completion = self.service.registry.control_completion().unwrap();
        waited_for_value(|| (completion.outstanding() == Some(0)).then_some(()))
            .expect("every control's record is retired");
        assert!(self.service.closed.try_recv().is_err());
    }
}

fn unknown(sent: AuthorityControlCommand) -> AuthorityControlAck {
    AuthorityControlAck {
        kind: sent.kind(),
        transaction: sent.transaction(),
        surface: sent.surface(),
        outcome: AuthorityControlOutcome::UnknownSurface,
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
            // Taken first: the service thread hands it out, and that thread
            // is about to wait for the lock below.
            let owner = focused.service.owner.clone();
            let lease = owner.lease();
            let control = focused.service.access.control_producer(&lease).unwrap();
            // The router stops at the first client's focus, so the control
            // accepted behind it is still waiting when its surface goes.
            let held = focused.service.registry.focused_surface.lock().unwrap();
            let first = AuthorityControlCommand::FocusSurface {
                transaction: TransactionId::from_raw(2),
                surface: focused.surface,
            };
            for (client, command) in [(focused.source.endpoint.client, first), (client, sent)] {
                control
                    .submit(&lease, AuthorityClientControlCommand { client, command })
                    .unwrap();
            }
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
        // The router answers one and the first client's writer the other, so
        // their order is open.
        let mut acks: Vec<_> = (0..2)
            .map(|_| focused.service.acks.recv_timeout(WAIT).unwrap())
            .collect();
        acks.sort_by_key(|ack| ack.client);
        assert_eq!(
            acks[0].acknowledgement.outcome,
            AuthorityControlOutcome::Delivered
        );
        assert_eq!(
            (acks[1].client, acks[1].acknowledgement),
            (client, unknown(sent))
        );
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
