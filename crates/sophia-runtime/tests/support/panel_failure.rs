//! The receiver can lose its peer without ever delivering the final
//! ResourceStatus. A trusted owner must still learn why the transfer ended.
use super::*;
use crate::private_transfer::{Failure, Scope, Target};
use sophia_protocol::{
    ContentReason, ShellContentRecord, shell_files::decode_shell_file_resource_status,
};
use std::sync::mpsc::TryRecvError;

fn fault(index: usize, number: u64, cause: Failure) -> TransferFault {
    TransferFault {
        scope: Scope {
            connection: GRANT.connection_epoch,
            grant: GRANT.content_grant_epoch,
            channel: 17,
            target: Target::Component(site(index).target),
        },
        number,
        cause,
    }
}

#[test]
fn revocation_does_not_report_a_transfer_fault() {
    let _resident_slot = resident_test_slot();
    let (mut f, mut c, fid, _tx) = Fixture::active(280);
    c.write(fid, 0, &first()).unwrap();
    assert!(matches!(f.reply(&mut c), Reply::Write(128)));
    let faults = f.faults.take().unwrap();
    assert_eq!(faults.try_recv(), Err(TryRecvError::Empty));
    f.wire.export_mut().revoke();
    assert_eq!(faults.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn a_lost_owner_does_not_hold_custody_or_stop_settlement() {
    let _resident_slot = resident_test_slot();
    let (mut f, mut c, fid, tx) = Fixture::active(280);
    drop(f.faults.take().unwrap());
    c.write(fid, 0, &first()).unwrap();
    assert!(matches!(f.reply(&mut c), Reply::Write(128)));
    // Establish EOF even if a concurrent child spawn still holds a copy.
    tx.shutdown(std::net::Shutdown::Write).unwrap();
    drop(tx);
    assert_eq!(f.visit(TOPOLOGY, Instant::now()), Ok(None));
    assert_eq!(f.wire.export().journal().size(), 280);
    assert_eq!(f.budget.used(), 0);
}

fn check_status(f: &Fixture, offset: u64, n: u64, status: u16, reason: ContentReason) {
    use sophia_9p::ReadOutcome;
    let journal = f.wire.export().journal();
    let ReadOutcome::Ready(b) = journal.read(offset, 88).unwrap() else {
        panic!("missing terminal status")
    };
    let r = decode_shell_file_resource_status(&b).unwrap();
    assert_eq!(r.transaction.raw(), n);
    let ShellContentRecord::ResourceStatus(s) = r.record else {
        panic!()
    };
    assert_eq!(
        (s.status, s.reason, s.admitted_bytes),
        (status, reason as u16, 0)
    );
    let ReadOutcome::Ready(b) = journal.read(offset + 88, 96).unwrap() else {
        panic!("missing release")
    };
    assert_eq!(&b[..4], b"ST1R");
    assert_eq!(b[40..48], n.to_le_bytes());
    assert_eq!(b[88..96], (reason as u64).to_le_bytes());
}

#[test]
#[ignore = "needs SOPHIA_PANEL_PEER with the --write-first test case"]
fn an_unread_failure_survives_the_producer_and_its_export() {
    let _resident_slot = resident_test_slot();
    use std::os::fd::OwnedFd;
    use std::process::{Command, Stdio};
    let (mut f, peer) = Fixture::new(560);
    let (rx, tx) = UnixStream::pair().unwrap();
    let mut socket = Some(rx);
    let mut child = Child(
        Command::new(std::env::var_os("SOPHIA_PANEL_PEER").unwrap())
            .arg("--write-first")
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .stdout(Stdio::from(OwnedFd::from(tx)))
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < end, "missing first write");
        f.wire.turn().unwrap();
        if f.wire.export().attached() {
            if let Some(rx) = socket.take() {
                f.select();
                f.grant(rx).unwrap();
            }
            if f.visit(TOPOLOGY, Instant::now()).unwrap() == Some(Step::Progress) {
                break;
            }
        }
        std::thread::yield_now();
    }
    // The peer made one bounded write. Advance the receiver's clock,
    // then hold the 9P driver still until the next write has failed.
    assert_eq!(f.wire.export().journal().size(), 96);
    let faults = f.faults.take().unwrap();
    assert_eq!(faults.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(f.visit(TOPOLOGY, end + WAIT), Ok(None));
    while child.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "producer waited for the journal");
        std::thread::yield_now();
    }
    assert!(child.0.wait().unwrap().success());
    assert_eq!(f.wire.export().journal().size(), 96 + 184 * 2);
    check_status(&f, 96, 1, 3, ContentReason::Timeout);
    check_status(&f, 280, 2, 4, ContentReason::Cancelled);
    assert_eq!(f.budget.used(), 0);
    f.wire.export_mut().revoke();
    drop(f);
    assert_eq!(faults.try_recv(), Ok(fault(0, 1, Failure::Deadline)));
    assert_eq!(faults.try_recv(), Err(TryRecvError::Disconnected));
}
