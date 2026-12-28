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

#[test]
#[ignore = "requires the disposable SDK candidate peer"]
fn sheet_sdk_presents_and_retires_two_copies() {
    serve(&["--candidate"]);
}

#[test]
#[ignore = "requires the disposable Lom role peer"]
fn sheet_lom_redraws_after_first_presentation() {
    serve_peer(&["--candidate"], true);
}

fn serve(args: &[&str]) {
    serve_peer(args, false);
}

fn serve_peer(args: &[&str], redraw: bool) {
    let executable = if redraw {
        "SOPHIA_PANEL_LOM_PEER"
    } else {
        "SOPHIA_PANEL_SHEET_PEER"
    };
    let (mut s, mut epochs) = base();
    s.prepare_panel_listener().unwrap();
    let path = s.socket_path().with_file_name("t533.sheet");
    let mut child = Child(
        Command::new(std::env::var_os(executable).unwrap())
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
    assert!(s.connection(&mut epochs).check_sheet_opening().is_err());
    s.arm_panel_sheet(&epochs).unwrap();
    s.connection(&mut epochs).check_sheet_opening().unwrap();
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
            s.connection(&mut epochs)
                .stage_panel_sheet(sheet::LAYOUT)
                .unwrap();
            s.connection(&mut epochs)
                .grant_content_allocation(1, placement.clone(), &[])
                .unwrap();
            break;
        }
    }
    assert!(!path.exists());
    let (binding, layout, peer) = s.connection(&mut epochs).take_panel_sheet().unwrap();
    assert!(s.connection(&mut epochs).check_sheet_opening().is_err());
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
    s.connection(&mut epochs)
        .check_panel_sheet(&binding)
        .unwrap();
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
                if let Some(token) = s
                    .connection(&mut epochs)
                    .poll_panel_sheet(&binding)
                    .unwrap()
                {
                    break token;
                }
            };
            assert_eq!((token.number(), token.freshness()), (n, freshness));
            if n == 1 {
                assert!(
                    s.connection(&mut epochs)
                        .request_panel_redraw(&binding)
                        .unwrap()
                );
            }
            s.connection(&mut epochs)
                .release_panel_sheet(&binding, token, outcome)
                .unwrap();
        }
    }
    if args == ["--candidate"] {
        present_copies(&mut s, &mut epochs, &binding, &pid, start, until, redraw);
    }
    while !exited(&s, &pid, until) {
        s.service_owner_turn(&mut epochs).unwrap();
    }
    assert!(child.0.wait().unwrap().success());
    s.disconnect(&mut epochs).unwrap();
    epochs.collect();
    assert_eq!(epochs.reserved_bytes(), 0);
}

fn present_copies(
    s: &mut ShellComponentTransport,
    epochs: &mut ContentEpochRegistry,
    binding: &crate::shell_transport::PanelSheetBinding,
    pid: &OwnedFd,
    start: Instant,
    until: Instant,
    redraw: bool,
) {
    use crate::shell_transport::wire::ContentWant;
    let destination = |generation| ContentResourceId { id: 1, generation };
    let placement = binding.snapshot();
    let grant = s.content_grant().unwrap();
    let output = placement.output;
    let allocations = std::slice::from_ref(placement);
    let context = crate::ContentCandidateContext {
        output,
        facts_generation: TOPOLOGY,
        interaction_generation: 1,
        allocations,
    };
    let mut shown = None;
    for n in 1..=2 {
        let token = loop {
            assert!(!exited(s, pid, until), "peer quit before copy {n}");
            s.service_owner_turn(epochs).unwrap();
            if let Some(token) = s.connection(epochs).poll_panel_sheet(binding).unwrap() {
                break token;
            }
        };
        assert_eq!(
            (token.number(), token.freshness()),
            (n, u64::from(redraw && n == 2))
        );
        s.connection(epochs)
            .release_panel_sheet(binding, token, crate::SheetOutcome::Copied)
            .unwrap();
        let resource = destination(n);
        assert!(
            epochs
                .resources(grant)
                .unwrap()
                .lease(grant, resource)
                .expect("Copied must admit the destination before releasing the source")
                .cpu_bytes()
                .is_none()
        );

        let mut permitted = false;
        loop {
            assert!(!exited(s, pid, until), "peer quit before presentation {n}");
            s.service_owner_turn(epochs).unwrap();
            let ms = start.elapsed().as_millis() as u64;
            s.service_content_demands(epochs, &[output], allocations)
                .unwrap();
            if let Some((id, d)) = s.next_content_demand(epochs) {
                assert!(!permitted);
                assert_eq!(id, tx(2 * n));
                assert_eq!(
                    (d.grant, d.output, d.allocation, d.demand_id, d.reason),
                    (grant, output, placement.allocation, n, 1)
                );
                s.grant_content_demand(epochs, id, output, 70 + n, ms)
                    .unwrap();
                permitted = true;
            }
            s.service_content_candidates(epochs, &[context], ms)
                .unwrap();
            let Some(submission) = s.next_content_submission(epochs) else {
                continue;
            };
            assert!(permitted);
            assert_eq!(submission, (output, n));
            let image = s.begin_content_submission(epochs, output, n, ms).unwrap();
            assert_eq!(image.interaction_generation, 1);
            assert_eq!(
                image.placements,
                [ContentPlacement {
                    resource,
                    surface_index: 0,
                    destination_x_px: 0,
                    destination_y_px: 0
                }]
            );
            assert_eq!(image.surfaces.len(), 1);
            let surface = &image.surfaces[0];
            assert_eq!(
                (
                    surface.allocation,
                    surface.scale_generation,
                    surface.role,
                    surface.edge,
                    surface.reservation_extent
                ),
                (placement.allocation, placement.scale_generation, 1, 1, 24)
            );
            assert_eq!(
                image.targets,
                [ContentTarget {
                    surface_index: 0,
                    action_kind: 1,
                    target_id: 7,
                    target_generation: 1,
                    action_id: 8,
                    bounds_px: ContentPixelRect {
                        x: 0,
                        y: 0,
                        width: 24,
                        height: 24
                    }
                }]
            );
            let description = image.resource(resource).unwrap().description();
            assert_eq!(
                (
                    description.grant,
                    description.resource,
                    description.width_px,
                    description.height_px
                ),
                (grant, resource, 1920, 24)
            );
            // Supply presentation only. Keep the real bundle until its replacement is shown.
            s.content_prepared(epochs, grant, output, n, 7, 8, ms)
                .unwrap();
            s.content_presented_at(epochs, grant, output, n, 100 + n, 7, 8, ms)
                .unwrap();
            shown = Some(image);
            if redraw && n == 1 {
                // Presented passes through the outbox. SS1N appends directly to the journal.
                while s.output_pending() || s.outcome_ack_pending() {
                    assert!(!exited(s, pid, until), "peer quit before Presented ack");
                    s.service_owner_turn(epochs).unwrap();
                }
                assert!(s.connection(epochs).request_panel_redraw(binding).unwrap());
            }
            break;
        }
    }

    loop {
        assert!(!exited(s, pid, until), "peer quit before retirement");
        s.service_owner_turn(epochs).unwrap();
        let Some((id, record)) = s.peek_content(ContentWant::Resource).unwrap() else {
            continue;
        };
        assert_eq!(id, tx(6));
        assert_eq!(
            record,
            ShellContentRecord::ResourceRetire(ContentResourceRetire {
                grant,
                resource: destination(1)
            })
        );
        assert_eq!(
            s.service_content_resources(epochs, start.elapsed().as_millis() as u64)
                .unwrap(),
            1
        );
        break;
    }
    let store = epochs.resources(grant).unwrap();
    assert!(store.lease(grant, destination(1)).is_err());
    assert!(store.lease(grant, destination(2)).is_ok());
    drop(shown);
}
