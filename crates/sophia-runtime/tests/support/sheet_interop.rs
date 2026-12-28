//! Supplied admission and placement, real SDK and Lom receiver in one child.
use super::*;
use crate::ContentStoreProfile;
use crate::shell_transport::negotiation_panel_tests::{POLICY, authorize, base, reserve};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
use rustix::process::{Pid, PidfdFlags, pidfd_open};
use std::io::{IoSlice, Seek};
use std::mem::MaybeUninit;
use std::os::fd::AsFd;

// Keep serving the control stream until the peer has consumed its allocation.
// The pidfd also wakes us if the child exits before connecting.
fn exited(s: &ShellComponentTransport, child: &OwnedFd, until: Instant) -> bool {
    let now = Instant::now();
    assert!(now < until, "sheet peer deadline");
    if s.output_pending() {
        return false;
    }
    let mut fds = s.poll_fds();
    fds.push(PollFd::new(child, PollFlags::IN));
    let span = Timespec::try_from(s.authentication_wait(now).min(until - now)).unwrap();
    assert!(
        poll(&mut fds, Some(&span)).unwrap() > 0,
        "sheet peer stalled"
    );
    fds.last().unwrap().revents().contains(PollFlags::IN)
}

#[test]
#[ignore = "requires the disposable SDK and Lom sheet peer"]
fn sheet_sdk_lom_peer_receives_one_marker() {
    serve(&[]);
}

#[test]
#[ignore = "requires the disposable SDK discovery and Lom sheet peer"]
fn sheet_sdk_lom_discovers_the_same_layout() {
    serve(&["--sheet"]);
}

#[test]
#[ignore = "requires the disposable SDK offer peer"]
fn sheet_sdk_settles_three_offers_in_order() {
    serve(&["--offers"]);
}

fn serve(args: &[&str]) {
    let (mut s, mut epochs) = base();
    s.prepare_panel_listener().unwrap();
    let path = s.socket_path().with_file_name("t533.sheet");
    let mut child = Child(
        Command::new(std::env::var_os("SOPHIA_PANEL_SHEET_PEER").unwrap())
            .env_clear()
            .arg(s.socket_path())
            .args(args)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let pid = pidfd_open(Pid::from_child(&child.0), PidfdFlags::empty()).unwrap();
    authorize(&mut s, child.0.id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    let timeout = Duration::from_secs(5);
    let start = Instant::now();
    let until = start + timeout;
    s.begin_sheet_file_negotiation(&epochs, 1, timeout, POLICY)
        .unwrap();
    child.0.stdin.take().unwrap().write_all(&[1]).unwrap();
    loop {
        if let Some(w) = s.poll_negotiation(&mut epochs, 65536).unwrap() {
            assert_eq!(
                (w.selected_revision, w.capabilities, w.connection_epoch),
                (17, 0x0400_0783, 1)
            );
            break;
        }
        assert!(!exited(&s, &pid, until), "peer exited during negotiation");
    }
    assert!(!path.exists());
    s.arm_panel_sheet(&epochs).unwrap();
    assert!(path.exists());
    let placement = snapshot(0);
    let facts = ContentOutputFactsEntry {
        output: placement.output,
        local_width: placement.logical.width,
        local_height: 1080,
        scale_generation: placement.scale_generation,
        scale_numerator: placement.scale_numerator,
        scale_denominator: placement.scale_denominator,
    };
    s.publish_content_output_facts(&mut epochs, tx(80), TOPOLOGY, vec![facts])
        .unwrap();
    loop {
        assert!(!exited(&s, &pid, until), "peer exited before allocation");
        s.service_owner_turn(&mut epochs).unwrap();
        s.service_content_allocation_requests(&mut epochs, &[], start.elapsed().as_millis() as u64)
            .unwrap();
        if let Some((_, request)) = s.next_content_allocation_request(&epochs) {
            assert_eq!(request.output, placement.output);
            assert_eq!(
                (
                    request.allocation_request_id,
                    request.operation,
                    request.role,
                    request.edge
                ),
                (1, 1, 1, 1)
            );
            assert_eq!((request.desired_width, request.desired_height), (1920, 24));
            assert_eq!(request.margins, placement.margins);
            s.stage_panel_sheet(&epochs, sheet::LAYOUT).unwrap();
            s.grant_content_allocation(&mut epochs, 1, placement.clone(), &[])
                .unwrap();
            break;
        }
    }
    assert!(!path.exists());
    let (binding, layout, peer) = s.take_panel_sheet(&epochs).unwrap();
    assert_eq!(layout, sheet::LAYOUT);
    assert_eq!(binding.snapshot(), &placement);
    let name = path.with_file_name("marker");
    let mut file = std::fs::File::create_new(&name).unwrap();
    std::fs::remove_file(name).unwrap();
    file.write_all(b"sheet61").unwrap();
    file.rewind().unwrap();
    assert!(
        rustix::io::fcntl_getfd(&file)
            .unwrap()
            .contains(rustix::io::FdFlags::CLOEXEC)
    );
    let rights = [file.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut ancillary = SendAncillaryBuffer::new(&mut space);
    assert!(ancillary.push(SendAncillaryMessage::ScmRights(&rights)));
    s.check_panel_sheet(&epochs, &binding).unwrap();
    assert!(Instant::now() < until);
    assert_eq!(
        sendmsg(
            peer.checked_socket().unwrap(),
            &[IoSlice::new(b"S")],
            &mut ancillary,
            SendFlags::DONTWAIT | SendFlags::NOSIGNAL
        )
        .unwrap(),
        1
    );
    if args == ["--offers"] {
        // Supplied copy outcomes. Only the transport and SDK are real.
        use crate::SheetOutcome::{Copied, Late, Withdrawn};
        for (n, freshness, outcome) in [(1, 0, Withdrawn), (2, 1, Copied), (3, 1, Late)] {
            let token = loop {
                assert!(!exited(&s, &pid, until), "peer quit before offer {n}");
                s.service_owner_turn(&mut epochs).unwrap();
                if let Some(token) = s.poll_panel_sheet(&epochs, &binding).unwrap() {
                    break token;
                }
            };
            assert_eq!((token.number(), token.freshness()), (n, freshness));
            if n == 1 {
                assert!(s.request_panel_redraw(&epochs, &binding).unwrap());
            }
            s.release_panel_sheet(&epochs, &binding, token, outcome)
                .unwrap();
        }
    }
    while !exited(&s, &pid, until) {
        s.service_owner_turn(&mut epochs).unwrap();
    }
    assert!(child.0.wait().unwrap().success());
    s.disconnect(&mut epochs).unwrap();
    epochs.collect();
    assert_eq!(epochs.reserved_bytes(), 0);
}
