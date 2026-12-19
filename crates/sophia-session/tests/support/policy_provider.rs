//! Supplied clipboard bytes and completion, with the Session edge owner,
//! independent grant issuer, Factotum, policy file and transfer service.
use super::*;
use crate::live_session::{LiveSelectionPolicy, metadata_shell::component_session::PolicyEdge};
use sophia_portal::{
    coordinator::{
        PortalCollection, PortalSource, PortalTransferCoordinator, PortalTransferFailure as Failure,
    },
    execution_fence::PortalExecutionFence,
    handlers::ClipboardPayloadHandler,
    recipient_object::PortalObjectRecipient,
};
use sophia_protocol::{
    NamespaceContext, PortalDecision, PortalGrant, PortalRequest, PortalTransfer, PortalTransferId,
    PortalTransferKind, portal_files::PortalFileLimits,
};
use std::sync::{atomic::AtomicUsize, mpsc::Receiver};

#[test]
fn policy_provider_rust_issuer_and_edge() {
    protected(None, None, true);
}

#[test]
#[ignore = "requires SOPHIA_POLICY_PEER built from the pinned C SDK"]
fn policy_provider_c_issuer_and_edge() {
    let path = PathBuf::from(std::env::var_os("SOPHIA_POLICY_PEER").unwrap());
    assert!(path.is_absolute() && path.is_file());
    protected(Some(path), None, true);
}

struct Source(AtomicUsize);
impl PortalSource for Source {
    fn generation(&self, _: &PortalRequest) -> Option<u64> {
        Some(7)
    }
    fn collect(
        &self,
        _: &PortalRequest,
        _: &PortalGrant,
        wait: &PortalCollection,
    ) -> Result<Vec<u8>, Failure> {
        wait.remaining()?;
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(b"hello".to_vec())
    }
}

pub(super) struct Join {
    pub reports: PathBuf,
    provider: Arc<issuer::PolicyProvider>,
    edge: PolicyEdge,
    owner: PortalTransferCoordinator,
    source: Arc<Source>,
    objects: Arc<PortalObjectRecipient>,
    asked: u64,
    answer: Option<Receiver<Result<(), Failure>>>,
    progressed: bool,
}

fn transfer(id: u64, source: u64) -> PortalTransfer {
    PortalTransfer {
        transfer: PortalTransferId::from_raw(id),
        source_namespace: NamespaceId::from_raw(source),
        target_namespace: NamespaceId::from_raw(42),
        kind: PortalTransferKind::Clipboard,
        mime_type: Some("UTF8_STRING".into()),
        decision: PortalDecision::Pending,
        generation: 7,
        byte_size: 5,
    }
}

impl Join {
    pub fn new(root: &std::path::Path, assignment: &mut issuer::Assignment) -> Self {
        let reports = root.join("prompt-reports");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&reports)
            .unwrap();
        let provider = Arc::new(issuer::PolicyProvider::new("inspect".to_owned()));
        let edge = PolicyEdge::new(&provider);
        assignment.prompts = Some(provider.clone());
        let from = NamespaceId::from_raw(41);
        let caps = NamespaceCapabilities::NONE.with_publish(NamespacePortalCapability::Clipboard);
        let mut registry = NamespaceRegistry::with_namespace(
            7,
            NamespaceContext::new(from, NamespaceProfile::Confined, caps).unwrap(),
        )
        .unwrap();
        let to = registry
            .create_namespace(
                NamespaceProfile::Confined,
                NamespaceCapabilities::NONE.with_request(NamespacePortalCapability::Clipboard),
            )
            .id;
        let other = registry
            .create_namespace(NamespaceProfile::Confined, caps)
            .id;
        assert_eq!((to.raw(), other.raw()), (42, 43));
        let policy = LiveSelectionPolicy {
            registry: Arc::new(Mutex::new(registry)),
            rules: vec![
                (PortalTransferKind::Clipboard, from, to),
                (PortalTransferKind::Clipboard, other, to),
            ],
            prompt: Some((from, to, provider.desk.clone())),
            #[cfg(all(
                feature = "portal-transport",
                target_pointer_width = "64",
                target_has_atomic = "64"
            ))]
            rings: Default::default(),
        };
        let source = Arc::new(Source(AtomicUsize::new(0)));
        let objects = Arc::new(PortalObjectRecipient::new(to));
        let owner = PortalTransferCoordinator::start(
            Arc::new(policy),
            source.clone(),
            objects.clone(),
            Arc::new(ClipboardPayloadHandler),
            PortalExecutionFence::default(),
            PortalFileLimits::defaults(7),
        )
        .unwrap();
        assert_eq!(
            owner.enqueue(transfer(10, 41)).try_recv(),
            Ok(Err(Failure::Denied))
        );
        Self {
            reports,
            provider,
            edge,
            owner,
            source,
            objects,
            asked: 0,
            answer: None,
            progressed: false,
        }
    }

    pub fn tick(&mut self) {
        if let Some(answer) = self.answer.as_ref() {
            if !self.progressed && self.reports.join("waiting").exists() {
                assert_eq!(self.asked, 4);
                assert_eq!(self.source.0.load(Ordering::Relaxed), 2);
                self.edge.progress();
                assert_eq!(
                    self.owner
                        .enqueue(transfer(20, 43))
                        .recv_timeout(Duration::from_secs(3))
                        .unwrap(),
                    Ok(())
                );
                assert!(matches!(
                    answer.try_recv(),
                    Err(std::sync::mpsc::TryRecvError::Empty)
                ));
                self.progressed = true;
                std::fs::write(self.reports.join("done"), []).unwrap();
            }
            if self.asked == 4 {
                return;
            }
            match answer.try_recv() {
                Ok(value) => {
                    assert_eq!(
                        value,
                        if self.asked == 2 {
                            Err(Failure::Denied)
                        } else {
                            Ok(())
                        }
                    );
                    let id = self.objects.current().unwrap();
                    assert_eq!(self.objects.read(id, 0, 5).unwrap(), b"hello");
                    self.answer = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(e) => panic!("{e}"),
            }
        }
        if self.provider.desk.has_provider() {
            let request = self.owner.enqueue(transfer(self.asked + 1, 41));
            match request.try_recv() {
                Ok(Err(Failure::Pressure)) => return,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                outcome => panic!("unexpected immediate answer {outcome:?}"),
            }
            self.asked += 1;
            self.answer = Some(request);
        }
    }
    pub fn finish(self, waits_for_progress: bool) {
        assert_eq!(self.asked, 4);
        assert_eq!(self.progressed, waits_for_progress);
        assert_eq!(
            self.answer
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .unwrap(),
            Err(Failure::Denied)
        );
        assert_eq!(
            self.source.0.load(Ordering::Relaxed),
            2 + usize::from(self.progressed)
        );
        self.edge.retire();
    }
}

#[test]
#[ignore = "independent provider in the protected test recipe"]
fn policy_provider_child() {
    use sophia_portal_client::policy::{Decision, Provider, Status};
    use sophia_portal_client::protocol::requester::TransferKind;
    let reports = PathBuf::from(std::env::var_os("SOPHIA_TEST_REPORTS").unwrap());
    let (relay, result) = settle("issue", None);
    assert_eq!(result["status"], "granted", "{result}");
    let grant = result["grant"].as_u64().unwrap();
    let names = sophia_namespace_client::Namespace::open(std::path::Path::new(
        result["directory"].as_str().unwrap(),
    ))
    .unwrap();
    let mut auth = sophia_launch_client::Client::over(
        names.connect("roles/portal").unwrap(),
        relay,
        NAMESPACE_CLIENT_UNAME,
        b"portal-client",
    )
    .unwrap();
    let end = Instant::now() + Duration::from_secs(8);
    while !auth.ready() {
        assert!(Instant::now() < end);
        auth.poll().unwrap();
        auth.wait_for_io(Duration::from_millis(10)).unwrap();
    }
    let admitted = auth.into_authenticated().unwrap();
    let mut client = Provider::start(admitted.role, admitted.root, grant).unwrap();
    let mut count = 0;
    loop {
        let now = Instant::now();
        assert!(now < end);
        match client.poll(now).unwrap() {
            Status::Waiting => std::thread::yield_now(),
            Status::Idle | Status::Answered => {
                std::thread::sleep(Duration::from_millis(2));
                client.request(Instant::now()).unwrap();
            }
            Status::Question(q) => {
                count += 1;
                assert_eq!(q.operation, TransferKind::Clipboard);
                assert_eq!(
                    (q.source, q.destination, q.generation, q.declared_bytes),
                    (41, 42, 7, 5)
                );
                if count == 4 {
                    std::fs::write(reports.join("waiting"), []).unwrap();
                    while !reports.join("done").exists() {
                        assert!(Instant::now() < end);
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    return;
                }
                let decision = if count == 2 {
                    Decision::Deny
                } else {
                    Decision::AllowOnce
                };
                client.answer(q, decision, Instant::now()).unwrap();
            }
        }
    }
}
