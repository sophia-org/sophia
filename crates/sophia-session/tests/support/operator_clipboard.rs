use super::*;
use sophia_portal::{coordinator::PortalPolicy, execution_fence::PortalExecutionFence};
use sophia_protocol::{
    NamespaceCapabilities, NamespaceContext, NamespaceId, PortalRequest, PortalTransferKind,
};
use std::{
    io::Read,
    sync::{Arc, mpsc},
};

struct Direction(NamespaceContext, NamespaceContext);

impl PortalPolicy for Direction {
    fn namespace(&self, id: NamespaceId) -> Option<NamespaceContext> {
        [self.0, self.1].into_iter().find(|ns| ns.id == id)
    }
    fn allow(&self, r: &PortalRequest) -> bool {
        r.transfer.kind == PortalTransferKind::Clipboard
            && r.transfer.source_namespace == self.0.id
            && r.transfer.target_namespace == self.1.id
    }
}

#[test]
#[ignore = "requires SOPHIA_DESKTOP_C and SOPHIA_DESKTOP_RUST peers"]
fn independent_clipboard_peers() {
    let c = std::env::var_os("SOPHIA_DESKTOP_C").unwrap();
    let rust = std::env::var_os("SOPHIA_DESKTOP_RUST").unwrap();
    for copy in [true, false] {
        let d = Desktop::new(4);
        let mut target = d.target;
        let mut driver = admission(3, 6);
        target.application.namespace.capabilities = NamespaceCapabilities::ALL;
        driver.namespace.capabilities = NamespaceCapabilities::ALL;
        let d = Desktop::with_windows(target, d.other);
        let mut windows = DriverService::new(SEAT, DEVICE, 1, 2, Duration::from_secs(2)).unwrap();
        windows.set_active(true);
        let w = windows.register(target).unwrap();
        let app = target.application.namespace;
        let (right, policy, app_mode, agent_mode) = if copy {
            (
                op::WindowAccess::CopyFromWindow,
                Direction(app, driver.namespace),
                "send",
                "receive",
            )
        } else {
            (
                op::WindowAccess::PasteToWindow,
                Direction(driver.namespace, app),
                "receive",
                "send",
            )
        };
        let mut owner = Approval::with_access(right);
        let (_indicator, grant) = owner.approve(scope(w));
        let (app, server) = UnixStream::pair().unwrap();
        let (mut transfer, agent) = grant
            .open_clipboard(
                &windows,
                driver,
                &d.scene(),
                server,
                Arc::new(policy),
                PortalExecutionFence::default(),
            )
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let mut children = Vec::new();
        for (path, mode, stream) in [(&c, app_mode, app), (&rust, agent_mode, agent)] {
            let mut child = Command::new(path)
                .env_clear()
                .arg(mode)
                .stdin(Stdio::from(OwnedFd::from(stream)))
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut out = child.stdout.take().unwrap();
            let tx = tx.clone();
            std::thread::spawn(move || {
                let expected = format!("desktop_peer {mode} pass\n");
                let mut line = vec![0; expected.len()];
                let _ = tx.send(out.read_exact(&mut line).is_ok() && line == expected.as_bytes());
            });
            children.push(child);
        }
        drop(tx);
        let end = Instant::now() + Duration::from_secs(5);
        let mut passed = 0;
        while passed < 2
            && Instant::now() < end
            && transfer.turn(&windows, Some(&d.scene())).unwrap()
        {
            match rx.recv_timeout(Duration::from_millis(1)) {
                Ok(true) => passed += 1,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                _ => break,
            }
        }
        if copy {
            assert!(owner.seat.stop_current());
        } else {
            assert!(!transfer.turn(&windows, None).unwrap());
        }
        assert!(!transfer.turn(&windows, Some(&d.scene())).unwrap());
        let clean: Vec<_> = children
            .into_iter()
            .map(|mut child| child.wait().unwrap().success())
            .collect();
        assert_eq!(passed, 2);
        assert_eq!(clean, [true, true]);
    }
}
