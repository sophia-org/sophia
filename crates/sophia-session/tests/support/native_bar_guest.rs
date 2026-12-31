//! Real Lom and Session launch. The test supplies output facts and renderer
//! callbacks. The protocol, allocation, copy, and candidate owners are real.
use super::*;
use crate::namespace_launch::NativeLimits;
use sophia_protocol::{
    ContentAllocationId, ContentLogicalRect, ContentMargins, ContentOutputFactsEntry,
    ContentOutputId, ContentPixelRect, TransactionId,
};

const OUTPUT: ContentOutputId = ContentOutputId {
    id: 1,
    generation: 1,
};
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 24;

pub(super) fn drive(
    transport: &mut ShellTransportConnection<'_>,
    now: u64,
    published: &mut bool,
    digests: &mut Vec<[u8; 32]>,
) -> bool {
    draw(transport, now, published, digests, WIDTH, 1080)
}

#[cfg(feature = "experimental-linux-shell")]
impl ShellComponentProcesses {
    pub(crate) fn draw_guest_panel(
        &mut self,
        key: ComponentConnectionKey,
        size: (u32, u32),
        published: &mut bool,
        digests: &mut Vec<[u8; 32]>,
    ) {
        let now = self.connections().content_clock_msec();
        self.with_connection(key, |wire| {
            draw(wire, now, published, digests, size.0, size.1)
        })
        .unwrap();
    }
}

fn draw(
    transport: &mut ShellTransportConnection<'_>,
    now: u64,
    published: &mut bool,
    digests: &mut Vec<[u8; 32]>,
    width: u32,
    output_height: u32,
) -> bool {
    if !std::mem::replace(published, true) {
        transport
            .publish_content_output_facts(
                TransactionId::from_raw(1),
                1,
                vec![ContentOutputFactsEntry {
                    output: OUTPUT,
                    local_width: width,
                    local_height: output_height,
                    scale_numerator: 1,
                    scale_denominator: 1,
                    scale_generation: 1,
                }],
            )
            .unwrap();
    }
    transport.service_content_resources(now).unwrap();
    transport
        .service_content_allocation_requests(&[], now)
        .unwrap();
    if let Some((_, request)) = transport.next_content_allocation_request() {
        assert_eq!(request.output, OUTPUT);
        transport
            .grant_content_allocation(
                request.allocation_request_id,
                ContentAllocationSnapshot {
                    native_opening: None,
                    output: OUTPUT,
                    allocation: ContentAllocationId {
                        id: 1,
                        generation: 1,
                    },
                    scale_generation: 1,
                    scale_numerator: 1,
                    scale_denominator: 1,
                    role: 1,
                    edge: 1,
                    margins: ContentMargins::default(),
                    logical: ContentLogicalRect {
                        x: 0,
                        y: 0,
                        width,
                        height: HEIGHT,
                    },
                    pixel: ContentPixelRect {
                        x: 0,
                        y: 0,
                        width,
                        height: HEIGHT,
                    },
                    parent: ContentAllocationId::default(),
                    anchor_parent_rect: ContentPixelRect::default(),
                    allowed_reservation_extent: HEIGHT,
                },
                &[],
            )
            .unwrap();
        println!("native-bar allocation={width}x24");
    }
    let snapshots = transport.content_allocation_snapshots();
    transport
        .service_content_candidates(
            &[ContentCandidateContext {
                output: OUTPUT,
                facts_generation: 1,
                interaction_generation: 1,
                allocations: &snapshots,
            }],
            now,
        )
        .unwrap();
    let Some((output, generation)) = transport.next_content_submission() else {
        return false;
    };
    assert_eq!(output, OUTPUT);
    let render = transport
        .begin_content_submission(output, generation, now)
        .unwrap();
    let [place] = render.placements.as_slice() else {
        panic!("expected one placement")
    };
    let image = render
        .resource(place.resource)
        .unwrap()
        .cpu_bytes()
        .unwrap();
    assert_eq!(image.len(), width as usize * HEIGHT as usize * 4);
    assert!(
        image.as_chunks::<4>().0.iter().any(|p| p != &image[..4]),
        "uniform layout"
    );
    assert!(
        image
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[..3].iter().all(|v| *v <= p[3]))
    );
    use sha2::{Digest, Sha256};
    assert_eq!(generation, digests.len() as u64 + 1);
    let hash: [u8; 32] = Sha256::digest(image).into();
    if let Some(previous) = digests.last() {
        assert_ne!(&hash, previous, "unchanged bar pixels");
    }
    digests.push(hash);
    transport
        .content_prepared(render.grant, output, generation, 7, 8, now)
        .unwrap();
    transport
        .content_presented_at(render.grant, output, generation, generation + 9, 7, 8, now)
        .unwrap();
    println!(
        "native-bar generation={generation} bytes={} prepared=1 presented=1",
        image.len()
    );
    true
}

#[test]
#[ignore = "tools/probes/t461/linux/pull/applications.sh --bar runs a disposable guest"]
fn authenticated_bar() {
    let mut auth = factotum::Fixture::new();
    let (mut processes, _directory) = owner(&auth.coordinator);
    processes
        .select_native_pixels(NativeLimits::open("/cg/lab".into()).unwrap())
        .unwrap();
    let wake = sophia_wake::Wake::new().unwrap();
    for revoke in [false, true] {
        let key = processes
            .start(
                0,
                |_, socket| {
                    let config = Path::new("/bar.kdl");
                    let domain =
                        ProtectionDomainSpec::bubblewrap([ProtectionDomainRole::MetadataShell])
                            .unwrap()
                            .path(ProtectionPath::read_only(socket.parent().unwrap()))
                            .unwrap()
                            .path(ProtectionPath::read_only(config))
                            .unwrap();
                    Ok(ProcessLaunchSpec::new("/usr/bin/lom-pull")
                        .arg("--serve")
                        .env("SOPHIA_SHELL_BAR_THICKNESS", "24")
                        .env("SOPHIA_SHELL_CONFIG", config)
                        .protection_domain(domain))
                },
                ShellContentAdmissionPolicy::Granted {
                    discrete_input: true,
                },
            )
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut published = false;
        let mut shown = None;
        let mut digests = Vec::new();
        let mut stop = false;
        while processes.process_retained(key) {
            assert!(
                Instant::now() < deadline,
                "bar timeout published={published} shown={shown:?} stop={stop}"
            );
            auth.tick();
            let visit = processes.visit_authenticated(
                65536,
                &mut auth.coordinator,
                wake.notifier(),
                Instant::now(),
            );
            for (_, welcome) in visit.negotiations.into_iter().flatten() {
                let welcome = welcome.unwrap();
                assert_eq!(
                    (welcome.selected_revision, welcome.capabilities),
                    (19, 0x10040783)
                );
                println!("native-bar revision=19 protected=1");
            }
            if !stop {
                assert!(
                    visit.processes.iter().all(Option::is_none),
                    "{:?}",
                    visit.processes
                );
                let failures = processes.turn_connected();
                assert!(failures.iter().all(Option::is_none), "{failures:?}");
                if processes.phase(key).unwrap() == ComponentConnectionPhase::Connected {
                    let now = processes.connections().content_clock_msec();
                    if processes
                        .with_connection(key, |t| drive(t, now, &mut published, &mut digests))
                        .unwrap()
                        && digests.len() == 2
                    {
                        shown.get_or_insert_with(Instant::now);
                    }
                    if shown.is_some_and(|t| t.elapsed() >= Duration::from_millis(25)) {
                        if revoke {
                            processes.request_stop(key).unwrap();
                            stop = true;
                            continue;
                        }
                        // A signal requests orderly shutdown. Revoking the
                        // connection first tests abrupt loss instead.
                        use rustix::process::{
                            Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal,
                        };
                        let supervisor = processes.slots[key.slot].process.as_mut().unwrap();
                        let wrapper = supervisor.child_id().unwrap();
                        let peer = supervisor.peer_id().unwrap();
                        let signal =
                            pidfd_open(Pid::from_raw(peer as i32).unwrap(), PidfdFlags::empty())
                                .unwrap();
                        let children = std::fs::read_to_string(format!(
                            "/proc/{wrapper}/task/{wrapper}/children"
                        ))
                        .unwrap();
                        assert_eq!(children.trim(), peer.to_string());
                        pidfd_send_signal(signal, Signal::TERM).unwrap();
                        while supervisor.poll().unwrap().is_none() {
                            assert!(Instant::now() < deadline, "bar did not exit on TERM");
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        assert!(supervisor.exit_status().unwrap().success());
                        println!("native-bar graceful=1");
                        stop = true;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(stop && shown.is_some());
        if revoke {
            // On revocation a partial child diagnostic can be the last
            // bytes on the serial console. Start a fresh receipt line.
            println!("\nnative-bar revoked=1");
        }
        assert_eq!(
            processes.phase(key).unwrap(),
            ComponentConnectionPhase::Revoked
        );
    }
    // The intake process is reaped on its own thread. Keep its parent
    // alive until the guest owner has no children on any surviving task.
    drop(processes);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let mut children = String::new();
        for task in std::fs::read_dir("/proc/self/task").unwrap() {
            match std::fs::read_to_string(task.unwrap().path().join("children")) {
                Ok(pids) => children.push_str(&pids),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => panic!("task children {e}"),
            }
        }
        if children.trim().is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "unreaped guest children {children}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("native-bar reaped=1");
}
