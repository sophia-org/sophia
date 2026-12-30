//! A shared Factotum connection for the launch tests and guest fixture.
use super::LaunchCoordinator;
use sophia_9p::{
    Limits,
    unix::{Server, Wake},
};
use sophia_factotum::{
    client::SessionClient,
    export::FactotumExport,
    launch::queue::{self, ConnectionOwner, Ingress},
    proto::{ChannelClass, Settings},
};
use std::{
    os::unix::net::UnixStream,
    sync::mpsc,
    thread::JoinHandle,
    time::{Duration, Instant},
};

pub(super) struct Agent {
    pub(super) ingress: Ingress,
    pub(super) owner: ConnectionOwner,
    wake: Wake,
    thread: Option<JoinHandle<()>>,
}
pub(super) fn namespaces() -> std::sync::Arc<std::sync::Mutex<sophia_runtime::NamespaceRegistry>> {
    use sophia_protocol::{NamespaceCapabilities, NamespaceContext, NamespaceId, NamespaceProfile};
    std::sync::Arc::new(std::sync::Mutex::new(
        sophia_runtime::NamespaceRegistry::with_namespace(
            31,
            NamespaceContext::new(
                NamespaceId::from_raw(1),
                NamespaceProfile::Confined,
                NamespaceCapabilities::NONE,
            )
            .unwrap(),
        )
        .unwrap(),
    ))
}
impl Agent {
    pub(super) fn new() -> Self {
        let (client, stream) = UnixStream::pair().unwrap();
        let (sender, receiver) = mpsc::sync_channel(1);
        let thread = std::thread::spawn(move || {
            let mut server = Server::new(
                FactotumExport::new(Settings {
                    owner: "fixture".into(),
                    pam_service: "fixture".into(),
                }),
                Limits::default(),
            )
            .unwrap();
            let connection = server.adopt(stream).unwrap_or_else(|_| panic!("adopt"));
            server.export_mut().admit(connection, ChannelClass::Session);
            sender.send(server.wake()).unwrap();
            while server.turn(Some(Duration::from_secs(1))).unwrap() {}
        });
        let wake = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        let client = SessionClient::over(client, Duration::from_secs(2)).unwrap();
        let (ingress, owner) = queue::channel();
        Self {
            ingress,
            owner: owner.connect(client),
            wake,
            thread: Some(thread),
        }
    }
    pub(super) fn until(
        &mut self,
        coordinator: &mut LaunchCoordinator,
        done: impl Fn(&LaunchCoordinator) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(coordinator) {
            assert!(
                Instant::now() < deadline,
                "shared launch coordinator progress deadline"
            );
            self.owner.poll(Instant::now()).unwrap();
            coordinator.poll(Instant::now()).unwrap();
            std::thread::yield_now();
        }
    }
}
impl Drop for Agent {
    fn drop(&mut self) {
        self.wake.stop();
        let result = self.thread.take().unwrap().join();
        if !std::thread::panicking() {
            result.unwrap();
        }
    }
}
