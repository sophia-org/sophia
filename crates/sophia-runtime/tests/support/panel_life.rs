//! The SDK's process owns the client. The test supplies the admission,
//! output placement, grant, discrete action and Engine completion only.
use super::*;
use crate::shell_transport::negotiation_panel_tests::{POLICY, authorize, base, reserve};
use crate::{ContentCandidateContext, ContentStoreProfile};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io::Read;

// The control socket is only for the final test barrier and noticing
// early child death. It carries no progress messages or timer ticks.
fn sleep(
    s: &ShellComponentTransport,
    marks: &UnixStream,
    until: Instant,
    pending: &[usize],
) -> Option<crate::ShellReadinessObservation> {
    if s.output_pending() {
        return None;
    }
    let subscription = s.readiness_subscription();
    let mut fds = s.poll_fds();
    let n = fds.len();
    fds.push(PollFd::new(marks, PollFlags::IN));
    let start = Instant::now();
    let limit = s
        .authentication_wait(start)
        .min(until.saturating_duration_since(start));
    let span = Timespec::try_from(limit).unwrap();
    let ready = poll(&mut fds, Some(&span)).unwrap();
    assert!(
        ready > 0 && start.elapsed() < limit,
        "owner wait expired: {pending:?} {limit:?} {fds:?}"
    );
    assert!(
        !fds[n].revents().intersects(PollFlags::HUP | PollFlags::ERR),
        "SDK exited before DONE: {pending:?}"
    );
    subscription.map(|sub| sub.observe(&fds[..n]).unwrap())
}

#[test]
#[ignore = "requires the separate Rust SDK peer in a disposable guest"]
fn private_sdk_lifetime_uses_one_connection_for_pixels_and_ordinary_records() {
    exercise(false, false);
}
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires the separate Rust SDK peer in a disposable guest"]
fn private_sdk_lifetime_accepts_only_the_admitted_peer_on_the_sibling_socket() {
    exercise(true, true);
    exercise(true, false);
}

fn exercise(sibling: bool, other: bool) {
    for count in [1, 2] {
        run(sibling, other, false, count);
    }
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
fn memory_bytes(key: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let value = status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap();
    value
        .trim()
        .strip_suffix(" kB")
        .unwrap()
        .parse::<u64>()
        .unwrap()
        * 1024
}

#[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
#[test]
#[ignore = "separate Rust SDK peer, procfs and one isolated test process"]
fn resident_sibling_refuses_before_mapping_then_admits_the_next_attempt() {
    for count in [1, 2] {
        run(true, false, true, count);
        run(true, false, false, count);
    }
}

fn run(sibling: bool, other: bool, short: bool, count: usize) {
    #[cfg(not(all(target_os = "linux", feature = "experimental-resident-transfer")))]
    assert!(!short);
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    let mut setup = None;
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    let prior = (memory_bytes("VmLck:"), memory_bytes("VmPin:"));
    let (mut s, mut epochs) = base();
    #[cfg(feature = "experimental-resident-transfer")]
    s.prepare_panel_listener().unwrap();
    let path = s.socket_path().with_file_name("pixel-v1.sock");
    let budget = ImageBudget::new(64 << 20);
    let account = test_budget(&budget);
    let (report, faults) = std::sync::mpsc::sync_channel(1);
    assert!(!path.exists());
    #[cfg(target_os = "linux")]
    assert!(s.arm_panel_stream(account.clone(), report.clone()).is_err());
    let (mut marks, reader) = UnixStream::pair().unwrap();
    marks.set_nonblocking(true).unwrap();
    let (rx, writer) = UnixStream::pair().unwrap();
    // For the wrong-pid control let the child submit allocations over 9P
    // with its inherited pixel route. Only the foreign socket queues on
    // the sibling listener, whose single pending place is already taken.
    let connect_sibling = sibling && !other;
    let mut stream = (!connect_sibling).then_some(rx);
    let mut child = Child(
        Command::new(std::env::var_os("SOPHIA_PANEL_HELLO").unwrap())
            .env_clear()
            .arg(s.socket_path())
            .arg(if connect_sibling {
                "--sibling"
            } else {
                "--life"
            })
            .stdin(Stdio::from(OwnedFd::from(reader)))
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .spawn()
            .unwrap(),
    );
    authorize(&mut s, child.0.id());
    reserve(&mut s, &mut epochs, 1, ContentStoreProfile::Legacy);
    s.begin_panel_file_negotiation(&epochs, 1, WAIT, POLICY)
        .unwrap();
    marks.write_all(&[1]).unwrap();
    let until = Instant::now() + WAIT;
    loop {
        assert!(Instant::now() < until);
        if let Some(w) = s.poll_negotiation(&mut epochs, 65536).unwrap() {
            assert_eq!((w.selected_revision, w.capabilities), (18, 0x0800_0783));
            break;
        }
        sleep(&s, &marks, until, &[]);
    }
    assert!(!path.exists());
    #[cfg(target_os = "linux")]
    if sibling {
        use std::os::unix::fs::PermissionsExt;
        #[cfg(not(feature = "experimental-resident-transfer"))]
        s.arm_panel_stream(account.clone(), report.clone()).unwrap();
        #[cfg(feature = "experimental-resident-transfer")]
        {
            setup = Some(
                s.arm_resident_panel_stream(account.clone(), report.clone(), short)
                    .unwrap(),
            );
        }
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(s.arm_panel_stream(account.clone(), report.clone()).is_err());
    }
    // The owner is the same uid but a different pid. Queue it first.
    let _foreign = other.then(|| UnixStream::connect(&path).unwrap());
    let pending_debit = budget.used();
    if sibling {
        assert!(pending_debit >= 128 * 1024);
    }
    let grant = s.content_grant().unwrap();
    s.open_indicator_interval(2);
    let snapshots = [snapshot(0), snapshot(1)];
    let outputs = snapshots.each_ref().map(|snap| snap.output);
    let facts = [0, 1].map(|i| {
        let a = &snapshots[i];
        ContentOutputFactsEntry {
            output: a.output,
            local_width: a.logical.width,
            local_height: [1080, 720][i],
            scale_generation: a.scale_generation,
            scale_numerator: a.scale_numerator,
            scale_denominator: 1,
        }
    });
    s.publish_content_output_facts(&mut epochs, tx(80), TOPOLOGY, facts[..count].to_vec())
        .unwrap();
    let mut counts = [0usize; 6];
    let mut done = Vec::new();
    let start = Instant::now();
    loop {
        assert!(Instant::now() < until, "stalled {counts:?}");
        let observed = sleep(&s, &marks, until, &counts);
        let mut buf = [0; 4];
        match marks.read(&mut buf) {
            Ok(0) => panic!("child left {counts:?}"),
            Ok(n) => {
                done.extend_from_slice(&buf[..n]);
                if done.len() == 4 {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => panic!("{e:?}"),
        }
        let ms = start.elapsed().as_millis() as u64;
        s.service_owner_observed(&mut epochs, observed).unwrap();
        s.service_content_allocation_requests(&mut epochs, &[], ms)
            .unwrap();
        if let Some((_, request)) = s.next_content_allocation_request(&epochs) {
            let i = counts[0];
            assert_eq!(request.output, outputs[i]);
            let accepted = s.grant_content_allocation(
                &mut epochs,
                request.allocation_request_id,
                snapshots[i].clone(),
                &[],
            );
            #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
            if let Some(setup) = &setup {
                if other || i + 1 < count {
                    assert!(setup.result().is_none());
                    assert_eq!((memory_bytes("VmLck:"), memory_bytes("VmPin:")), prior);
                } else {
                    let receipt = setup.result().expect("owner missing setup receipt");
                    assert_eq!(receipt.images, 2 * count);
                    assert_eq!(receipt.charged, budget.used());
                    assert!(receipt.queue >= 131072);
                    assert!(receipt.required >= receipt.extent + receipt.queue);
                    if short {
                        assert_eq!(
                            receipt.result,
                            Err(crate::private_transfer::Failure::Budget)
                        );
                        assert!(matches!(
                            accepted,
                            Err(ShellTransportError::WrongContentGrant)
                        ));
                        assert_eq!(receipt.charged, 0);
                        assert!(
                            !budget.disposal_started(),
                            "a refused panel set reached storage"
                        );
                        assert_eq!((memory_bytes("VmLck:"), memory_bytes("VmPin:")), prior);
                        assert!(!path.exists());
                        assert!(s.panel_request().is_none());
                        assert!(!s.wire.as_ref().unwrap().export().disclose_transfer());
                        eprintln!("short panel set refused before mapping {receipt:?}");
                        return;
                    }
                    assert_eq!(receipt.result, Ok(()));
                    assert!(budget.disposal_started());
                    assert_eq!(receipt.charged, receipt.required);
                    assert_eq!(memory_bytes("VmLck:") - prior.0, receipt.extent);
                    assert_eq!(memory_bytes("VmPin:") - prior.1, receipt.extent);
                    eprintln!("one registered set, VmPin delta={}", receipt.extent);
                    eprintln!("native panel budget and VmLck agree {receipt:?}");
                }
            }
            if sibling && i + 1 < count {
                assert_eq!(budget.used(), pending_debit);
            }
            if other && i + 1 == count {
                assert!(matches!(
                    accepted,
                    Err(ShellTransportError::WrongContentGrant)
                ));
                assert!(!path.exists());
                assert_eq!(budget.used(), 0);
                return;
            }
            accepted.unwrap();
            counts[0] += 1;
            assert_eq!(path.exists(), sibling && i + 1 < count);
        }
        if counts[0] != count {
            continue;
        }
        if let Some(socket) = stream.take() {
            let admission = s
                .wire
                .as_ref()
                .unwrap()
                .server
                .export()
                .admission_context()
                .unwrap();
            let cfg = PanelChannel {
                admission,
                grant,
                channel: 17,
                topology: TOPOLOGY,
                outputs: (0..count)
                    .map(|i| PanelOutput {
                        output: outputs[i],
                        allocation: snapshots[i].allocation,
                        target: site(i).target,
                    })
                    .collect(),
                engine: EngineInstance::next().unwrap(),
                budget: account.clone(),
                socket,
                report: report.clone(),
            };
            s.connection(&mut epochs)
                .start_panel_transfer(cfg, Instant::now())
                .unwrap();
        }
        if s.connection(&mut epochs)
            .service_panel_transfer(Instant::now(), ms)
            .unwrap()
            == Some(Step::Complete)
        {
            counts[1] += 1;
        }
        counts[5] += s.service_content_resources(&mut epochs, ms).unwrap();
        s.service_content_demands(&mut epochs, &outputs[..count], &snapshots[..count])
            .unwrap();
        if let Some((_, d)) = s.next_content_demand(&epochs) {
            s.grant_content_demand(&mut epochs, tx(90 + d.demand_id), d.output, d.demand_id, ms)
                .unwrap();
        }
        let ctx = outputs.map(|output| ContentCandidateContext {
            output,
            facts_generation: TOPOLOGY,
            interaction_generation: 4,
            allocations: &snapshots,
        });
        s.service_content_candidates(&mut epochs, &ctx, ms).unwrap();
        if let Some((o, n)) = s.next_content_submission(&epochs) {
            assert_eq!(n as usize, counts[2] + 1);
            let a = &snapshots[counts[2]];
            assert_eq!(o, a.output);
            let image = s.begin_content_submission(&mut epochs, o, n, ms).unwrap();
            let bytes = image
                .resource(ContentResourceId {
                    id: n,
                    generation: 1,
                })
                .unwrap()
                .cpu_bytes()
                .unwrap();
            assert_eq!(bytes.len(), (a.pixel.width * a.pixel.height * 4) as usize);
            assert!(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|b| *b == [n as u8, 2, 3, 255])
            );
            s.content_prepared(&mut epochs, grant, o, n, 7, 8, ms)
                .unwrap();
            s.content_presented_at(&mut epochs, grant, o, n, n + 9, 7, 8, ms)
                .unwrap();
            s.send_content_action(
                &mut epochs,
                tx(100 + n),
                &ContentAction {
                    grant,
                    output: o,
                    candidate_generation: n,
                    presentation_epoch: n + 9,
                    interaction_generation: 4,
                    allocation: a.allocation,
                    target_id: 1,
                    target_generation: 1,
                    action_id: 1,
                    event_id: n,
                    kind: 1,
                    reason: 0,
                },
            )
            .unwrap();
            counts[2] += 1;
        }
        if let Some((id, ack)) = s.poll_content_action_ack(&mut epochs).unwrap() {
            assert_eq!((id, ack.disposition), (tx(50 + ack.event_id), 1));
            assert_eq!(ack.event_id as usize, counts[3] + 1);
            s.retain_content_action_reservations(|n| n != ack.event_id);
            counts[3] += 1;
        }
        if let Some((id, a)) = s.poll_indicator_activation(&mut epochs).unwrap() {
            assert_eq!(s.polled_indicator_interval(), Some(2));
            assert_eq!(
                (id, a.event_id as usize),
                (tx(60 + a.event_id), counts[4] + 1)
            );
            s.finish_indicator_activation(
                &mut epochs,
                id,
                &a,
                ShellIndicatorActivationStatus::Accepted,
                0,
            )
            .unwrap();
            counts[4] += 1;
        }
    }
    assert_eq!(done, b"DONE");
    assert_eq!(counts, [count; 6]);
    assert!(faults.try_recv().is_err());
    marks.write_all(&[2]).unwrap();
    let mut finished = [PollFd::new(&marks, PollFlags::IN)];
    let span = Timespec::try_from(until.saturating_duration_since(Instant::now())).unwrap();
    assert_eq!(poll(&mut finished, Some(&span)).unwrap(), 1);
    assert!(finished[0].revents().contains(PollFlags::HUP));
    assert!(child.0.wait().unwrap().success());
    s.disconnect(&mut epochs).unwrap();
    epochs.collect();
    #[cfg(all(target_os = "linux", feature = "experimental-resident-transfer"))]
    {
        budget.check_disposals();
        assert_eq!((memory_bytes("VmLck:"), memory_bytes("VmPin:")), prior);
    }
    assert_eq!(budget.used(), 0);
    assert_eq!(epochs.reserved_bytes(), 0);
}
