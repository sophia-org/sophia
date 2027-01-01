//! A real pull bar beside two outputs, for a disposable guest without a screen.
//! Run by `tools/probes/t461/linux/pull/launcher.sh --named-bar CLIENT`, and by
//! its `--agent-bar` with two sizes and a layout.
//!
//! Real: the process owner, launch authentication, cgroup leaf, intake helper,
//! revision 20 handshake, Session's component service with its connector lookup
//! and placement, output facts, allocation and the client's own pixels. The
//! client is the Rust SDK's sophia-slider-rs, which refuses any number of
//! outputs but one.
//! Supplied: both displays, their connector names, the committed primary, the
//! Factotum fixture and the flip. Nothing here is evidence of scanout.
use super::*;
use crate::live_session::tests::lock_provider_factotum as factotum;
use crate::namespace_launch::NativeLimits;
use crate::shell_component_processes::ComponentProcessEvent;
use sophia_config::ShellPointerPermissions;

const CLIENT: &str = "/usr/bin/sophia-slider-rs";
const GROUPS: &str = "/cg/lab";
const THICKNESS: u16 = 24;
const LIMIT: Duration = Duration::from_secs(20);

/// Session's own lines so far. This process runs no other test.
static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// One write for the whole line, started on a new one. The client writes to the
/// same console, and could otherwise get in after the newline.
fn console(line: &str) {
    use std::io::Write;
    let line = format!("\n{line}\n");
    std::io::stdout().write_all(line.as_bytes()).unwrap();
}

fn session_line(line: &str) {
    SAID.lock().unwrap().push(line.into());
    console(line);
}

/// What Session said of a failure of any kind, or of a start it refused.
fn failures() -> Vec<String> {
    let said = SAID.lock().unwrap();
    let failed = |line: &&String| line.contains("_failed ") || line.contains("=start_refused ");
    said.iter().filter(failed).cloned().collect()
}

/// Widths differ, so the client's own request says which output it was told of.
fn supplied_displays() -> [HeadlessOutput; 2] {
    [(LEFT, 640, 360), (RIGHT, 800, 600)].map(|(id, width, height)| HeadlessOutput {
        id,
        size: Size { width, height },
        scale: 1,
    })
}

struct Desktop {
    h: Harness,
    /// The displays and where each is. A test removes one by taking its row off.
    heads: Vec<HeadlessOutput>,
    bounds: Vec<(OutputId, Rect)>,
    /// Pictures that the supplied flip showed.
    flips: u32,
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    key: ComponentConnectionKey,
    /// The group of this launch. Each serves only one.
    leaf: usize,
    end: Instant,
    /// What the client negotiated, and how its process ended.
    revision: Option<u16>,
    retired: usize,
}

impl Desktop {
    /// Starts the bar with LEFT as the primary and RIGHT on `right`.
    fn start(leaf: usize, connector_name: &str, right: &str) -> Self {
        let heads = supplied_displays();
        let bounds = crate::live_session::wm_output_bounds(&heads);
        Self::start_on(leaf, connector_name, right, &heads, bounds)
    }

    fn start_on(
        leaf: usize,
        connector_name: &str,
        right: &str,
        heads: &[HeadlessOutput],
        bounds: Vec<(OutputId, Rect)>,
    ) -> Self {
        let mut h = Harness::inventory(1, None);
        let (_root, mut wm) = wm_on_both(LEFT);
        wm.public.as_mut().unwrap().output_capabilities = vec![
            connector(LEFT, "pci-a", "DP-2"),
            connector(RIGHT, "pci-b", right),
        ];
        h.wm = Some(wm);
        h.backend = SessionContentFixture::new(heads).unwrap();
        let selection = ShellComponentConfig {
            id: "bar".into(),
            role: ShellComponentRole::Bar,
            executable: CLIENT.into(),
            config: None,
            reservation: None,
            gpu: ShellGpuMode::Denied,
            transport: sophia_config::ShellTransportSelection::NineP2000L,
            services: Vec::new(),
            service_actions: Vec::new(),
            pointer: ShellPointerPermissions {
                press: true,
                drag: true,
                ..Default::default()
            },
            each_output: false,
            preferred_output: Some(connector_name.into()),
        };
        let root = h.root.join("supervised");
        std::fs::create_dir(&root).unwrap();
        h.owner = ShellComponentSession::prepare(
            &[selection],
            THICKNESS,
            None,
            &root,
            ShellContentAdmissionPolicy::Granted {
                discrete_input: true,
            },
        )
        .unwrap();
        h.owner
            .enable_shell_r20(sophia_runtime::ContentPointerPermissions {
                hover: false,
                press: true,
                drag: true,
            })
            .unwrap();
        h.owner.set_presentation_available(true).unwrap();
        let namespaces = factotum::namespaces();
        let auth = factotum::Fixture::with_namespaces(namespaces.clone());
        // A test build leaves the login's cgroup to the caller.
        h.owner
            .processes
            .select_native_pixels(NativeLimits::open(GROUPS.into()).unwrap())
            .unwrap();
        h.owner
            .authenticate(&auth.coordinator, &mut namespaces.lock().unwrap())
            .unwrap();
        let key = h.owner.start(0).unwrap();
        Self {
            h,
            heads: heads.to_vec(),
            bounds,
            flips: 0,
            auth,
            wake: sophia_wake::Wake::new().unwrap(),
            key,
            leaf,
            end: Instant::now() + LIMIT,
            revision: None,
            retired: 0,
        }
    }

    fn poll(&mut self) {
        assert!(
            Instant::now() < self.end,
            "bar stalled: phase={:?} revision={:?}",
            self.h.owner.phase(self.key),
            self.revision
        );
        self.auth.tick();
        let visit = self
            .h
            .owner
            .poll_authenticated(64 * 1024, &mut self.auth.coordinator, self.wake.notifier())
            .unwrap();
        for (key, welcome) in visit.negotiations.into_iter().flatten() {
            assert_eq!(key, self.key);
            self.revision = Some(welcome.unwrap().selected_revision);
        }
        for event in visit.processes.into_iter().flatten() {
            match event {
                ComponentProcessEvent::ProcessRetired(key, Ok(())) if key == self.key => {
                    self.retired += 1;
                }
                other => panic!("{other:?}"),
            }
        }
    }

    /// Finishes the login and the handshake, before any service pass.
    fn connect(&mut self) {
        while self.revision.is_none() {
            self.poll();
        }
        assert_eq!(self.revision, Some(20));
        assert_eq!(
            self.h.owner.phase(self.key).unwrap(),
            ComponentConnectionPhase::Connected
        );
    }

    /// One Session service pass, which polls the owner itself.
    fn service(&mut self) {
        assert!(Instant::now() < self.end, "the bar stalled");
        self.auth.tick();
        std::mem::swap(&mut self.h.coordinator, &mut self.auth.coordinator);
        self.h
            .service_at(&self.heads, &self.bounds, ComponentPresentation::Active);
        std::mem::swap(&mut self.h.coordinator, &mut self.auth.coordinator);
    }

    /// Session passes until the bar has its space, then this display alone until
    /// the picture is up. No pass may meet the frame, because it has no KMS.
    fn first_picture(&mut self, output: OutputId) -> ContentResourceLease {
        while self.allocated().is_empty() {
            self.service();
        }
        assert_eq!(self.allocated()[0].0, content_id(output), "wrong output");
        loop {
            self.poll();
            if let Some(picture) = self.take_picture(output) {
                return picture;
            }
        }
    }

    /// The rest of Session's content pass, with a supplied flip: the same
    /// credit, admission and projection.
    fn take_picture(&mut self, output: OutputId) -> Option<ContentResourceLease> {
        use super::super::super::super::content::reconnect_fixture::prepare_on;
        let heads = &self.heads;
        let h = &mut self.h;
        let lease = h
            .owner
            .with_service(self.key, |service, wire| {
                let ShellComponentService::Bar(bar) = service else {
                    panic!("panel")
                };
                let allocations = wire.content_allocation_snapshots();
                let now = crate::shell_component_connections::content_now_msec();
                wire.service_content_resources(now).unwrap();
                wire.service_content_demands(&[content_id(output)], &allocations)
                    .unwrap();
                if let Some((transaction, demand)) = wire.next_content_demand() {
                    assert_eq!(demand.output, content_id(output));
                    wire.grant_content_demand(transaction, demand.output, 1, now)
                        .unwrap();
                }
                wire.service_content_candidates(
                    &[ContentCandidateContext {
                        output: content_id(output),
                        facts_generation: 1,
                        interaction_generation: 1,
                        allocations: &allocations,
                    }],
                    now,
                )
                .unwrap();
                let (submitted, generation) = wire.next_content_submission()?;
                assert_eq!(submitted, content_id(output));
                let bundle = wire
                    .begin_content_submission(submitted, generation, now)
                    .unwrap();
                let [placement] = bundle.placements.as_slice() else {
                    panic!("one placement expected")
                };
                let lease = bundle.resource(placement.resource).unwrap().clone();
                prepare_on(&mut bar.content, wire, &mut h.backend, heads, bundle);
                Some(lease)
            })
            .unwrap()?;
        h.backend.simulate_submit(output);
        h.backend.simulate_completion(output);
        self.flips += 1;
        Some(lease)
    }

    fn placement(&mut self) -> Placement {
        with_bar(&mut self.h, self.key, |bar| bar.placement)
    }

    fn allocated(&mut self) -> Vec<(ContentOutputId, u32, u32)> {
        self.h
            .owner
            .with_service(self.key, |_, wire| {
                wire.content_allocation_snapshots()
                    .iter()
                    .map(|a| (a.output, a.pixel.width, a.pixel.height))
                    .collect()
            })
            .unwrap()
    }

    fn reserved(&self) -> Vec<OutputId> {
        let bands = self.h.owner.work_area_bands();
        bands.iter().map(|band| band.output).collect()
    }

    fn members(&self) -> String {
        std::fs::read_to_string(format!("{GROUPS}/p{}/cgroup.procs", self.leaf)).unwrap()
    }

    /// Reaps the process and hands back every byte. How the process ended is in
    /// Session's own line, which the checker reads.
    fn finish(mut self) {
        self.end = Instant::now() + LIMIT;
        self.h.owner.request_shutdown().unwrap();
        while self.h.owner.process_retained(self.key) {
            self.poll();
        }
        assert_eq!(
            self.retired, 1,
            "one process is reaped and its connection closed"
        );
        assert_eq!(self.members(), "");
        self.h
            .owner
            .settle_revocations(Some(self.h.backend.runtime_mut()))
            .unwrap();
        let mut shown = std::mem::replace(
            &mut self.h.backend,
            SessionContentFixture::new(&[output()]).unwrap(),
        );
        shown.teardown();
        let Ok((_, left)) = self.h.owner.finish_after_backend_drop(shown) else {
            panic!("the bar still owns something")
        };
        assert!(left.quiescent(), "{left:?}");
    }
}

#[test]
#[ignore = "requires sophia-slider-rs, sophia-intake and a fresh /cg/lab in a disposable guest"]
fn guest_a_real_pull_bar_stays_on_its_connectors_output() {
    // Session's own words for each end.
    crate::install_session_output(crate::SessionOutput::new(session_line, session_line)).unwrap();
    for (leaf, name, right, expected) in [
        (1, "HDMI-A-2", "HDMI-A-2", RIGHT),
        (2, "pci-b/DP-2", "DP-2", RIGHT),
        (3, "unplugged", "HDMI-A-2", LEFT),
    ] {
        let mut desktop = Desktop::start(leaf, name, right);
        desktop.connect();
        let picture = desktop.first_picture(expected);
        let pid = desktop
            .h
            .owner
            .processes
            .authenticated_supervisor(desktop.key)
            .unwrap()
            .peer_id()
            .unwrap();
        assert!(
            desktop
                .members()
                .lines()
                .any(|line| line == pid.to_string())
        );
        // The width comes from the client, which knows only the facts it got.
        let display = supplied_displays().into_iter().find(|d| d.id == expected);
        let width = display.unwrap().size.width as u32;
        let row = [(content_id(expected), width, u32::from(THICKNESS))];
        assert_eq!(desktop.allocated(), row, "{name}");
        let image = picture.description();
        assert_eq!(
            (image.width_px, image.height_px),
            (width, u32::from(THICKNESS))
        );
        let pixels = picture.cpu_bytes().unwrap();
        assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
        drop(picture);

        // Now nothing names this output any more. The launch keeps it.
        let other = if expected == LEFT { RIGHT } else { LEFT };
        let wm = desktop.h.wm.as_mut().unwrap();
        set_primary(wm, other);
        wm.public.as_mut().unwrap().output_capabilities.clear();
        let until = Instant::now() + Duration::from_millis(100);
        while Instant::now() < until {
            desktop.service();
        }
        assert_eq!(desktop.placement(), Placement::On(expected));
        assert_eq!(desktop.allocated(), row, "{name}");
        assert_eq!(desktop.reserved(), [expected], "{name}");
        desktop.finish();
        println!(
            "pull-bar displays=supplied name={name} output={} width={width} end=logout",
            expected.raw()
        );
    }
    ambiguous_connector_is_refused();
}

/// Two outputs answer to the name, so the attempt ends before it draws.
fn ambiguous_connector_is_refused() {
    let mut desktop = Desktop::start(4, "DP-2", "DP-2");
    desktop.connect();
    desktop.service();
    assert_eq!(
        desktop.h.owner.phase(desktop.key).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    assert!(desktop.reserved().is_empty());
    assert!(desktop.h.owner.retry_at[desktop.key.slot].is_some());
    desktop.finish();
    println!("pull-bar displays=supplied name=DP-2 refused=ambiguous");
}

/// What the caller of `--agent-bar` asked for: `WxH WxH horizontal|vertical`.
fn requested_desktop() -> ([HeadlessOutput; 2], Vec<(OutputId, Rect)>) {
    let request = std::env::var("SOPHIA_AGENT_BAR").unwrap();
    let words: Vec<_> = request.split(' ').collect();
    let [left, right, layout] = words[..] else {
        panic!("{request}")
    };
    let heads = [(LEFT, left), (RIGHT, right)].map(|(id, size)| {
        let (width, height) = size.split_once('x').unwrap();
        let (width, height) = (width.parse().unwrap(), height.parse().unwrap());
        assert!((320..=3840).contains(&width) && (240..=2160).contains(&height));
        HeadlessOutput {
            id,
            size: Size { width, height },
            scale: 1,
        }
    });
    let mut bounds = crate::live_session::wm_output_bounds(&heads);
    match layout {
        "horizontal" => {}
        "vertical" => {
            bounds[1].1.x = 0;
            bounds[1].1.y = bounds[0].1.height;
        }
        _ => panic!("{layout}"),
    }
    (heads, bounds)
}

/// The space left for windows on `output`, as Session computes it.
fn work_area(desktop: &Desktop, output: OutputId) -> Rect {
    let root = crate::live_session::wm_root_bounds(&desktop.bounds).unwrap();
    sophia_engine::reduce_output_work_areas(
        root,
        desktop.bounds.iter().copied(),
        &[],
        &desktop.h.owner.work_area_bands(),
    )
    .into_iter()
    .find(|area| area.output == output)
    .unwrap()
    .work
    .unwrap()
}

/// A bar that asked for `name`, with its first picture shown on `expected`.
/// The second output is on HDMI-A-2. The primary is the first.
fn shown_bar(leaf: usize, name: &str, expected: OutputId) -> Desktop {
    let (heads, bounds) = requested_desktop();
    let mut desktop = Desktop::start_on(leaf, name, "HDMI-A-2", &heads, bounds);
    desktop.connect();
    let picture = desktop.first_picture(expected);
    let pixels = picture.cpu_bytes().unwrap();
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
    drop(picture);
    while desktop.reserved().is_empty() {
        desktop.service();
    }
    desktop
}

/// Session passes for long enough to act on a change.
fn settle(desktop: &mut Desktop) {
    let until = Instant::now() + Duration::from_millis(100);
    while Instant::now() < until {
        desktop.service();
    }
}

/// The connector asked for and the primary are supplied. The other values are
/// measured, and the checker works out what they must be.
#[test]
#[ignore = "requires sophia-slider-rs, sophia-intake and a fresh /cg/lab in a disposable guest"]
fn guest_an_agent_asks_for_a_bar_on_two_outputs() {
    crate::install_session_output(crate::SessionOutput::new(session_line, session_line)).unwrap();
    for (leaf, name, expected, other) in
        [(1, "HDMI-A-2", RIGHT, LEFT), (2, "unplugged", LEFT, RIGHT)]
    {
        let mut desktop = shown_bar(leaf, name, expected);
        let rows = desktop.allocated();
        let [(output, width, height)] = rows[..] else {
            panic!("{rows:?}")
        };
        let areas = [expected, other].map(|output| {
            let area = work_area(&desktop, output);
            format!("{},{},{},{}", area.x, area.y, area.width, area.height)
        });
        assert_eq!(desktop.reserved(), [expected]);
        console(&format!(
            "agent-bar requested={name} output={} primary={} revision={} bar={width}x{height} \
             work_area={} other_work_area={} flips={}",
            output.id,
            LEFT.raw(),
            desktop.revision.unwrap(),
            areas[0],
            areas[1],
            desktop.flips,
        ));
        if expected == LEFT {
            // The bar that stays is told nothing of the output that goes.
            desktop.heads.pop();
            desktop.bounds.pop();
            settle(&mut desktop);
            assert_eq!(desktop.placement(), Placement::On(LEFT));
            assert_eq!(desktop.allocated(), rows);
            assert_eq!(desktop.reserved(), [LEFT]);
            assert_eq!(
                desktop.h.owner.phase(desktop.key).unwrap(),
                ComponentConnectionPhase::Connected
            );
            console(&format!(
                "agent-bar lost={} bar_on={} kept",
                RIGHT.raw(),
                output.id
            ));
        }
        desktop.finish();
    }

    // At revision 20 the loss of its own output ends the bar. Session says so and
    // spaces a retry in that one pass, while the bar was sound before it. A
    // shutdown also revokes the bar, but does neither.
    let mut desktop = shown_bar(3, "HDMI-A-2", RIGHT);
    let slot = desktop.key.slot;
    assert_eq!(
        desktop.h.owner.phase(desktop.key).unwrap(),
        ComponentConnectionPhase::Connected
    );
    assert!(desktop.h.owner.retry_at[slot].is_none());
    assert_eq!(failures(), [""; 0]);
    desktop.heads.pop();
    desktop.bounds.pop();
    desktop.service();
    let lost = "sophia_shell_component schema=1 status=service_failed slot=0 connection_epoch=1 \
                content_grant_epoch=1 source=bar stage=idle cause=output_removed";
    assert_eq!(failures(), [lost]);
    assert!(desktop.h.owner.retry_at[slot].is_some());
    assert_eq!(
        desktop.h.owner.phase(desktop.key).unwrap(),
        ComponentConnectionPhase::Revoked
    );
    assert!(desktop.reserved().is_empty());
    desktop.finish();
    // The shutdown that followed failed at nothing.
    assert_eq!(failures(), [lost]);
    console(&format!(
        "agent-bar lost={0} bar_on={0} disconnected",
        RIGHT.raw()
    ));
}
