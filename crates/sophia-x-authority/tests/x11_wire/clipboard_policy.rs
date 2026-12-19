//! Supply the provider admission. Session tests use the protected issuer.
use super::*;
use sophia_9p::{ConnectionId, Errno, OpenFlags, export::*};
use sophia_portal::{
    client_files::{PortalClientFiles, PortalClientNode as Node},
    recipient_object::PortalObjectRecipient,
};
use sophia_runtime::authenticated_files::{PreparedFileRoot, ProtectedFiles};

pub(super) fn provider(prompts: Arc<PortalPrompts>) -> impl FnMut(bool) {
    let ns = NamespaceId::from_raw(862);
    let objects =
        PortalObjectRecipient::policy_provider(ns, 38.try_into().unwrap(), prompts, || true);
    let mut files = PortalClientFiles::new(ns, Arc::new(objects), 1).unwrap();
    files.bind_connection(ConnectionId(1)).unwrap();
    files
        .prepare_authenticated_root(&AttachContext {
            connection: ConnectionId(1),
            peer: None,
            uname: b"namespace-client",
            aname: b"portal-client",
            n_uname: u32::MAX,
        })
        .unwrap()
        .publish();
    let mut opened = files.open(&Node::Policy, OpenFlags(2)).unwrap();
    let mut last = 0;
    move |allow| {
        let end = std::time::Instant::now() + Duration::from_secs(3);
        let q = loop {
            match files.read(&Node::Policy, &mut opened, 0, 64) {
                Ok(ReadOutcome::Ready(q)) => break q,
                Err(Errno::EAGAIN) if std::time::Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                _ => panic!("no current policy question"),
            }
        };
        assert_eq!(&q[..8], b"SPQ1\x01\0\0\0");
        assert_eq!(&q[24..32], &860u64.to_le_bytes());
        assert_eq!(&q[32..40], &861u64.to_le_bytes());
        let id = u64::from_le_bytes(q[16..24].try_into().unwrap());
        assert!(id > last);
        last = id;
        let mut bytes = b"SPA1\0\0\0\0".to_vec();
        bytes[4] = if allow { 2 } else { 1 };
        bytes.extend_from_slice(&q[8..24]);
        assert_eq!(files.write(&Node::Policy, &mut opened, 0, &bytes), Ok(24));
        assert_eq!(
            files.write(&Node::Policy, &mut opened, 0, &bytes),
            Err(Errno::ESTALE)
        );
    }
}
