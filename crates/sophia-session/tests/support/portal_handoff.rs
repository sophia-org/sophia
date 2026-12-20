//! Independent peers use the issuer, Factotum and the real portal owner.
use super::*;
use sophia_portal::{
    coordinator::PortalPolicy,
    execution_fence::PortalExecutionFence,
    handoff::{Approval, Item, Operation},
};
use sophia_protocol::{
    NamespaceContext, NamespaceId, PortalRequest, PortalTransferId, PortalTransferKind,
};
use std::{
    fs::File,
    os::{fd::AsFd, unix::fs::FileExt},
};

const MODES: [&str; 6] = ["open", "save", "http", "https", "mailto", "tel"];
fn operation(mode: &str) -> (Operation, &'static str) {
    match mode {
        "open" | "cancel_open" => (Operation::Open, ""),
        "save" | "cancel_save" => (Operation::Save, ""),
        "http" => (Operation::Http, "http://example.test/a"),
        "https" => (Operation::Https, "https://example.test/b"),
        "mailto" => (Operation::Mailto, "mailto:user@example.test"),
        "tel" => (Operation::Tel, "tel:+15550123"),
        _ => panic!("unknown fixture"),
    }
}

#[test]
fn protected_handoff_rust_peer() {
    for mode in MODES {
        run_role(None, None, false, Some(mode));
    }
}

#[test]
fn protected_handoff_cancel_preserves_source_and_leaves_no_save() {
    run_role(None, None, false, Some("cancel_open"));
    run_role(None, None, false, Some("cancel_save"));
}

#[test]
#[ignore = "requires SOPHIA_HANDOFF_PEER built from the pinned C SDK"]
fn protected_handoff_c_peer() {
    let path = PathBuf::from(std::env::var_os("SOPHIA_HANDOFF_PEER").unwrap());
    assert!(path.is_absolute() && path.is_file());
    for mode in MODES {
        run_role(Some(path.clone()), None, false, Some(mode));
    }
}

struct Policy {
    source: NamespaceContext,
    target: NamespaceContext,
    kind: PortalTransferKind,
}

impl PortalPolicy for Policy {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.source, self.target].into_iter().find(|n| n.id == id)
    }
    fn allow(&self, r: &PortalRequest) -> bool {
        let t = &r.transfer;
        t.source_namespace == self.source.id
            && t.target_namespace == self.target.id
            && t.generation == 7
            && t.transfer.raw() == 17
            && t.kind == self.kind
    }
}

pub(super) struct Trial {
    mode: &'static str,
    root: PathBuf,
    policy: Arc<Policy>,
}
impl Trial {
    pub(super) fn new(mode: &'static str, f: &Fixture, assignment: &issuer::Assignment) -> Self {
        let (op, _) = operation(mode);
        let peer = assignment.recipes["inspect"].1.context.id;
        let kind = if op.file() {
            PortalTransferKind::FileHandoff
        } else {
            PortalTransferKind::UriOpen
        };
        let other = f
            .service
            .registry
            .lock()
            .unwrap()
            .create_namespace(NamespaceProfile::Confined, NamespaceCapabilities::NONE)
            .id;
        let (source, target) = if op == Operation::Save {
            (peer, other)
        } else {
            (other, peer)
        };
        // Explicit rights on just this registration, independent of the ambient recipe.
        let source = NamespaceContext::new(
            source,
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE.with_publish(kind.capability()),
        )
        .unwrap();
        let target = NamespaceContext::new(
            target,
            NamespaceProfile::Confined,
            NamespaceCapabilities::NONE.with_request(kind.capability()),
        )
        .unwrap();
        let root = f.root.join("owner-only");
        std::fs::create_dir(&root).unwrap();
        if op == Operation::Open {
            std::fs::write(root.join("input"), b"opened").unwrap();
        }
        Self {
            mode,
            root,
            policy: Arc::new(Policy {
                source,
                target,
                kind,
            }),
        }
    }
    pub(super) fn install(&self, pending: &mut crate::namespace_launch::PendingNamespaceClient) {
        let (op, uri) = operation(self.mode);
        let dir = File::open(&self.root).unwrap();
        let item = match op {
            Operation::Open => Item::open(&dir, "input"),
            Operation::Save => Item::save(dir, "output".to_owned()),
            _ => Item::uri(op, uri.to_owned()),
        }
        .unwrap();
        let types = if op.file() {
            vec!["application/octet-stream".into(), "text/plain".into()]
        } else {
            vec!["text/uri-list".into()]
        };
        let approval = Approval {
            source: self.policy.source.id,
            destination: self.policy.target.id,
            transfer: PortalTransferId::from_raw(17),
            generation: 7.try_into().unwrap(),
            types,
            item,
        };
        pending
            .approve_handoff(
                "inspect".to_owned(),
                approval,
                self.policy.clone(),
                PortalExecutionFence::default(),
            )
            .unwrap();
    }
    pub(super) fn check(self) {
        match self.mode {
            "save" => assert_eq!(std::fs::read(self.root.join("output")).unwrap(), b"saved"),
            "open" | "cancel_open" => {
                assert_eq!(std::fs::read(self.root.join("input")).unwrap(), b"opened");
            }
            _ => assert_eq!(std::fs::read_dir(&self.root).unwrap().count(), 0),
        }
        eprintln!("protected handoff mode={} passed", self.mode);
    }
}

#[test]
#[ignore = "independent handoff peer inside the protected issuer"]
fn handoff_client_child() {
    use sophia_portal_client::handoff::{Handoff, Status, seal};
    let mode = std::env::var("SOPHIA_TEST_HANDOFF").unwrap();
    let (op, expected) = operation(&mode);
    let cancel = matches!(mode.as_str(), "cancel_open" | "cancel_save");
    let end = Instant::now() + Duration::from_secs(9);
    let (grant, names, admitted) = admitted_portal(end);
    let side = if op.file() {
        Some(
            names
                .inspection_channel(admitted.role.as_fd())
                .unwrap()
                .expect("file channel"),
        )
    } else {
        None
    };
    let mut client = Handoff::start(
        admitted.role,
        admitted.root,
        grant,
        op,
        side,
        Instant::now(),
        end,
    )
    .unwrap();
    loop {
        let now = Instant::now();
        match client.poll(now).unwrap() {
            Status::Idle => client.request(now).unwrap(),
            Status::Waiting => std::thread::yield_now(),
            Status::Offered => {
                let offer = client.offer().unwrap();
                let id = offer.identity();
                assert_eq!(
                    (id.operation, id.grant, id.transfer, id.generation),
                    (op, grant, 17, 7)
                );
                let index = if op.file() {
                    assert_eq!(offer.types(), ["application/octet-stream", "text/plain"]);
                    2
                } else {
                    assert_eq!(offer.types(), ["text/uri-list"]);
                    1
                };
                let file = (op == Operation::Save).then(|| seal(b"saved").unwrap());
                if cancel {
                    client.choose(id, 0, None, now).unwrap();
                } else {
                    client.choose(id, index, file.as_ref(), now).unwrap();
                }
                assert!(client.choose(id, index, file.as_ref(), now).is_err());
            }
            Status::Opened(f) => {
                assert_eq!(mode, "open");
                let mut bytes = [0; 6];
                f.read_exact_at(&mut bytes, 0).unwrap();
                assert!(
                    bytes == *b"opened"
                        && f.metadata().unwrap().len() == 6
                        && f.write_at(b"x", 0).is_err()
                );
                break;
            }
            Status::Saved(n) => {
                assert_eq!((mode.as_str(), n), ("save", 5));
                break;
            }
            Status::Uri(uri) => {
                assert!(uri == expected);
                break;
            }
            Status::Cancelled => {
                assert!(cancel, "unexpected cancellation of {mode}");
                break;
            }
        }
    }
    assert!(client.poll(Instant::now()).is_err());
}
