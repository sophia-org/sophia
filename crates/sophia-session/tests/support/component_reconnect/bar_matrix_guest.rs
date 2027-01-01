//! One bar connection on two fixed outputs, for a disposable guest without a
//! screen. Run by `tools/probes/t461/linux/pull/launcher.sh --bar-matrix`, which
//! first asks `the_host_is_ready` of the same build and boots nothing if it fails.
//! It must compile without `experimental-target-pointer`, which `base` leaves out.
//!
//! Real: the process owner, launch authentication, cgroup leaf, intake helper,
//! handshake, component service, allocation, work area, input routing and the
//! client's own pixels. Supplied: both displays, the committed primary, the
//! Factotum fixture and the flip. An output's picture is composed in software
//! from the lowered layers. Nothing here is evidence of scanout.
use super::*;
use crate::live_session::tests::{
    application_lease_routing::route_presented_outputs, lock_provider_factotum as factotum,
};
use crate::live_session::{
    ApplicationRouteLeaseState, ContentRouting, PersistentLiveLayout, PhysicalInputRoutingMode,
    SessionPointerPlacement,
};
use crate::namespace_launch::NativeLimits;
use crate::shell_component_processes::ComponentProcessEvent;
use sha2::{Digest, Sha256};
use sophia_protocol::{ContentLimits, DeviceId, InputEventKind, InputEventPacket, Point, SeatId};

/// The bar on every output. Only the trial host can hold it.
#[cfg(all(
    feature = "experimental-output-host",
    not(feature = "experimental-combined-frame-job")
))]
#[path = "bar_matrix_each.rs"]
mod each;
#[path = "bar_matrix_loss.rs"]
mod loss;

const CLIENTS: [(&str, &str); 2] = [
    ("c", "/usr/bin/sophia-bar-c"),
    ("rust", "/usr/bin/sophia-bar-rust"),
];
const GROUPS: &str = "/cg/lab";
const THICKNESS: u16 = 24;
const LIMIT: Duration = Duration::from_secs(20);

/// Session's own lines so far. This process runs no other test.
static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// One write for the whole line, started on a new one, because the client
/// writes to the same console.
fn console(line: &str) {
    use std::io::Write;
    std::io::stdout()
        .write_all(format!("\n{line}\n").as_bytes())
        .unwrap();
}

fn session_line(line: &str) {
    SAID.lock().unwrap().push(line.into());
    console(line);
}

/// The output bindings, the two-output host and the direct shell, as `launcher.sh`
/// compiles them for a profile. A receipt names the profile, so the build must match.
fn features(profile: &str) -> [bool; 3] {
    match profile {
        "legacy-off" => [false, false, false],
        "legacy" => [true, false, false],
        "legacy-host" => [true, true, false],
        "base" | "pointer" => [true, true, true],
        other => panic!("{other}"),
    }
}

const BUILT: [bool; 3] = [
    cfg!(feature = "experimental-output-bindings"),
    cfg!(feature = "experimental-output-host"),
    cfg!(feature = "experimental-linux-shell"),
];

/// `SCENARIO PROFILE WxH WxH LAYOUT`, as the launcher checked it.
#[derive(Clone)]
struct Request {
    scenario: String,
    profile: String,
    /// The outputs at launch. A scenario may change them later.
    heads: Vec<HeadlessOutput>,
    bounds: Vec<(OutputId, Rect)>,
}

impl Request {
    // Legacy fixed, stacked: neither attached connector matches the
    // configured one. Row order and the active output favour the wrong bar.
    fn missing_preference(&self) -> bool {
        !self.each_output() && self.scenario == "fixed" && self.bounds[1].1.y != 0
    }

    fn each_output(&self) -> bool {
        match self.profile.as_str() {
            "legacy" | "legacy-off" | "legacy-host" => false,
            "base" | "pointer" => true,
            other => panic!("{other}"),
        }
    }
}

fn request() -> Request {
    let request = std::env::var("SOPHIA_BAR_MATRIX").expect("run by launcher.sh --bar-matrix");
    let words: Vec<_> = request.split(' ').collect();
    let [
        scenario @ ("fixed" | "change" | "layout" | "lock" | "mirror" | "move" | "pressure"
        | "capacity" | "loss" | "unplug"),
        profile,
        left,
        right,
        layout,
    ] = words[..]
    else {
        panic!("{request}")
    };
    let heads = [(LEFT, left), (RIGHT, right)].map(|(id, size)| {
        let (width, height) = size.split_once('x').unwrap();
        HeadlessOutput {
            id,
            size: Size {
                width: width.parse().unwrap(),
                height: height.parse().unwrap(),
            },
            scale: 1,
        }
    });
    let mut bounds = crate::live_session::wm_output_bounds(&heads);
    match layout {
        "horizontal" => {}
        "vertical" => (bounds[1].1.x, bounds[1].1.y) = (0, bounds[0].1.height),
        _ => panic!("{layout}"),
    }
    Request {
        scenario: scenario.into(),
        profile: profile.into(),
        heads: heads.into(),
        bounds,
    }
}

/// Session's own preparation of the launch. Only the profile entry asks for
/// every output, as on a real desktop.
fn prepare(h: &mut Harness, client: &str, asked: &Request) {
    let pointer = asked.profile == "pointer";
    let selection = ShellComponentConfig {
        id: "bar".into(),
        role: ShellComponentRole::Bar,
        executable: client.into(),
        config: None,
        reservation: None,
        gpu: ShellGpuMode::Denied,
        transport: sophia_config::ShellTransportSelection::NineP2000L,
        services: Vec::new(),
        service_actions: Vec::new(),
        // Only `pointer` offers TARGET_POINTER, and only it is granted anything.
        pointer: sophia_config::ShellPointerPermissions {
            hover: false,
            press: pointer,
            drag: pointer,
        },
        preferred_output: asked.missing_preference().then(|| "DP-3".into()),
        each_output: asked.each_output(),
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
    .unwrap_or_else(|error| panic!("bar-matrix host refused the launch: {error}"));
}

/// Needs no guest, group or client. Legacy takes the one bar of today.
fn ready() -> Request {
    let request = request();
    assert_eq!(
        features(&request.profile),
        BUILT,
        "this build is not the one that profile {} names",
        request.profile
    );
    let each_output = request.each_output();
    assert!(
        matches!(request.scenario.as_str(), "fixed") || each_output == (request.scenario != "loss"),
        "only a legacy bar runs loss, and it runs no other change"
    );
    // That feature leaves out the two-output measurement.
    assert!(
        !each_output || cfg!(not(feature = "experimental-combined-frame-job")),
        "this build cannot measure two outputs"
    );
    for (_, client) in CLIENTS {
        prepare(&mut Harness::inventory(1, None), client, &request);
    }
    request
}

#[test]
#[ignore = "asked by launcher.sh --bar-matrix before it boots a guest"]
fn the_host_is_ready() {
    ready();
}

struct Desktop {
    h: Harness,
    /// What Session has now, in physical pixels and then in desktop units.
    heads: Vec<HeadlessOutput>,
    bounds: Vec<(OutputId, Rect)>,
    auth: factotum::Fixture,
    wake: sophia_wake::Wake,
    key: ComponentConnectionKey,
    /// The group of this launch. Each serves only one.
    leaf: usize,
    end: Instant,
    /// The revision and the capabilities that the client negotiated.
    welcome: Option<(u16, u64)>,
    /// Welcomes, so a second attempt shows.
    launches: u32,
    retired: u32,
}

impl Desktop {
    fn start(asked: &Request, leaf: usize, client: &str) -> Self {
        let mut h = Harness::inventory(1, None);
        let primary = if asked.missing_preference() {
            RIGHT
        } else {
            LEFT
        };
        h.wm = Some(wm_on_both(primary).1);
        if asked.missing_preference() {
            let wm = h.wm.as_mut().unwrap();
            wm.public.as_mut().unwrap().output_capabilities = vec![
                connector(LEFT, "pci-a", "DP-1"),
                connector(RIGHT, "pci-b", "DP-2"),
            ];
            set_active(&mut h, LEFT);
        }
        h.backend = SessionContentFixture::new(&asked.heads)
            .unwrap()
            .with_viewports(&asked.bounds);
        h.backend.keep_pictures();
        #[cfg(feature = "experimental-target-pointer")]
        let each_output = asked.each_output();
        prepare(&mut h, client, asked);
        // Both older SDK panels are built for revision 20 and take no other.
        #[cfg(feature = "experimental-target-pointer")]
        if !each_output {
            h.owner
                .enable_shell_r20(sophia_runtime::ContentPointerPermissions {
                    hover: false,
                    press: true,
                    drag: true,
                })
                .unwrap();
        }
        h.owner.set_presentation_available(true).unwrap();
        let namespaces = factotum::namespaces();
        let auth = factotum::Fixture::with_namespaces(namespaces.clone());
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
            heads: asked.heads.clone(),
            bounds: asked.bounds.clone(),
            auth,
            wake: sophia_wake::Wake::new().unwrap(),
            key,
            leaf,
            end: Instant::now() + LIMIT,
            welcome: None,
            launches: 0,
            retired: 0,
        }
    }

    fn poll(&mut self) {
        assert!(
            Instant::now() < self.end,
            "bar stalled: phase={:?} welcome={:?}",
            self.h.owner.phase(self.key),
            self.welcome
        );
        self.auth.tick();
        let visit = self
            .h
            .owner
            .poll_authenticated(64 * 1024, &mut self.auth.coordinator, self.wake.notifier())
            .unwrap();
        for (key, welcome) in visit.negotiations.into_iter().flatten() {
            assert_eq!(key, self.key);
            let welcome = welcome.unwrap();
            self.launches += 1;
            self.welcome = Some((welcome.selected_revision, welcome.capabilities));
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

    fn rearrange(&mut self, heads: Vec<HeadlessOutput>, bounds: Vec<(OutputId, Rect)>) {
        rebuild(&mut self.h, &heads, &bounds);
        (self.heads, self.bounds) = (heads, bounds);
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

    fn allocated(&mut self) -> Vec<sophia_runtime::ContentAllocationSnapshot> {
        self.h
            .owner
            .with_service(self.key, |_, wire| {
                wire.content_allocation_snapshots().to_vec()
            })
            .unwrap()
    }

    /// Session passes until the one bar has its space, and then its picture.
    fn first_picture(&mut self) -> (OutputId, ContentResourceLease) {
        while self.allocated().is_empty() {
            self.service();
        }
        let rows = self.allocated();
        let [bar] = rows.as_slice() else {
            panic!("{rows:?}")
        };
        let output = OutputId::from_raw(bar.output.id);
        loop {
            self.poll();
            if let Some(picture) = self.take_picture(output) {
                return (output, picture);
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
        Some(lease)
    }

    fn work_areas(&self) -> Vec<[i32; 4]> {
        work_areas(&self.h, &self.bounds)
    }

    /// One click, and then the client's answer.
    fn click(&mut self, at: (i32, i32)) {
        route_click(&mut self.h, &self.heads, &self.bounds, at);
        // No content pass: the client may now ask for its popout, whose frame
        // this fixture does not show.
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            self.poll();
            let scenes = self.h.backend.runtime().input_projections();
            self.h
                .owner
                .with_service(self.key, |service, wire| {
                    let ShellComponentService::Bar(bar) = service else {
                        panic!("panel")
                    };
                    bar.service_actions_from(wire, scenes.iter().flat_map(|s| &s.content))
                        .unwrap();
                })
                .unwrap();
        }
    }

    /// Reaps the process and hands back every byte. Session's own line says how
    /// the process ended, and the checker reads it.
    fn finish(mut self) {
        self.end = Instant::now() + LIMIT;
        self.h.owner.request_shutdown().unwrap();
        while self.h.owner.process_retained(self.key) {
            self.poll();
        }
        assert_eq!(self.retired, 1);
        assert!(self.members().is_empty());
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

    /// The client, and every process in its group except Session's wrapper.
    fn client(&self) -> (String, Vec<String>) {
        let owner = &self.h.owner.processes;
        let client = owner.authenticated_supervisor(self.key).unwrap();
        let pid = client.peer_id().unwrap().to_string();
        // Session starts a wrapper, which starts the client. Both are in the group.
        let wrapper = parent(&pid);
        assert_eq!(parent(&wrapper), std::process::id().to_string());
        let mut members = self.members();
        assert!(members.contains(&pid) && members.contains(&wrapper));
        members.retain(|member| *member != wrapper);
        (pid, members)
    }

    fn members(&self) -> Vec<String> {
        let path = format!("{GROUPS}/p{}/cgroup.procs", self.leaf);
        let members = std::fs::read_to_string(path).unwrap();
        members.lines().map(Into::into).collect()
    }
}

/// Session's order for a rebuild: pause the bar, settle what is over, put the
/// outputs to the runtime, resume.
fn rebuild(h: &mut Harness, heads: &[HeadlessOutput], bounds: &[(OutputId, Rect)]) {
    let Harness { owner, backend, .. } = h;
    owner.pause_presentation(true).unwrap();
    owner
        .settle_revocations(Some(backend.runtime_mut()))
        .unwrap();
    backend.replace_outputs(heads, bounds).unwrap();
    owner.set_presentation_available(true).unwrap();
}

fn work_areas(h: &Harness, bounds: &[(OutputId, Rect)]) -> Vec<[i32; 4]> {
    let root = crate::live_session::wm_root_bounds(bounds).unwrap();
    let areas = sophia_engine::reduce_output_work_areas(
        root,
        bounds.iter().copied(),
        &[],
        &h.owner.work_area_bands(),
    );
    bounds
        .iter()
        .map(|(output, _)| {
            let area = areas.iter().find(|area| area.output == *output).unwrap();
            let work = area.work.unwrap();
            [work.x, work.y, work.width, work.height]
        })
        .collect()
}

/// Where a target of the bar is on the desktop, as presented. Without a number
/// the bar must have only one.
fn target(backend: &SessionContentFixture, output: OutputId, number: Option<u64>) -> (i32, i32) {
    let scenes = backend.runtime().input_projections();
    let scene = scenes.iter().find(|scene| scene.output == output).unwrap();
    let [binding] = scene.content.as_slice() else {
        panic!("one bar expected")
    };
    let wanted = |target: &&sophia_engine::PresentedContentTarget| {
        number.is_none_or(|number| target.target_id == number)
    };
    let targets: Vec<_> = binding.targets.iter().filter(wanted).collect();
    let [target] = targets.as_slice() else {
        panic!("one target expected: {:?}", binding.targets)
    };
    let (view, at, inner) = (
        binding.transform.viewport,
        target.allocation_logical,
        target.bounds_px,
    );
    // A target is in pixels, and the desktop is not.
    let scale = (target.allocation_pixel.width / at.width) as i32;
    (
        view.x + at.x + (inner.x + inner.width as i32 / 2) / scale,
        view.y + at.y + (inner.y + inner.height as i32 / 2) / scale,
    )
}

/// A press and its release at a desktop position, through Session's own
/// router.
fn route_click(
    h: &mut Harness,
    heads: &[HeadlessOutput],
    bounds: &[(OutputId, Rect)],
    (x, y): (i32, i32),
) -> usize {
    let point = Point {
        x: f64::from(x),
        y: f64::from(y),
    };
    let button = |pressed| InputEventKind::PointerButton {
        button: 272,
        pressed,
    };
    let events = [InputEventKind::PointerMotion, button(true), button(false)];
    let events = (1..)
        .zip(events)
        .map(|(serial, kind)| InputEventPacket {
            serial,
            seat: SeatId::from_raw(1),
            device: DeviceId::from_raw(1),
            time_msec: serial,
            kind,
            global_position: Some(point),
            target_surface: None,
            local_position: None,
        })
        .collect();
    let mut pointer = SessionPointerPlacement::default();
    pointer.set_output_bounds(bounds.iter().map(|(_, rect)| *rect).collect());
    let mut captures = sophia_engine::ContentCaptureState::default();
    let Harness {
        owner,
        backend,
        catalog,
        ..
    } = h;
    let content = ContentRouting {
        captures: Some(&mut captures),
        #[cfg(feature = "experimental-target-pointer")]
        bar_input: component_service::pointer::BarInput::new(
            Some(&mut *owner),
            Some(backend.runtime()),
        )
        .unwrap(),
    };
    let (report, delivered, _) = route_presented_outputs(
        events,
        &mut ApplicationRouteLeaseState::default(),
        &mut pointer,
        &PersistentLiveLayout::default(),
        (heads, backend.runtime().input_projections()),
        PhysicalInputRoutingMode::Full,
        content,
    );
    assert!(delivered.is_empty(), "an application got the click");
    for target in report.content_activations {
        component_service::issue_component_activation(owner, target, backend.runtime(), catalog)
            .unwrap()
            .expect("a presented target must issue");
    }
    let dismissed = report.content_dismissals.len();
    for popout in report.content_dismissals {
        component_service::issue_component_dismissal(owner, popout, backend.runtime())
            .unwrap()
            .expect("a presented popout must be dismissed");
    }
    dismissed
}

fn parent(pid: &str) -> String {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix("PPid:"));
    line.unwrap().trim().into()
}

/// The size of each picture memory that a process maps, by its inode.
fn mapped_pictures(process: &str) -> Vec<u64> {
    let maps = std::fs::read_to_string(format!("/proc/{process}/maps")).unwrap();
    let mut sizes = std::collections::BTreeMap::<&str, u64>::new();
    for line in maps.lines().filter(|l| l.contains("/memfd:sophia-pixels")) {
        let mut words = line.split_ascii_whitespace();
        let (start, end) = words.next().unwrap().split_once('-').unwrap();
        let at = |hex| u64::from_str_radix(hex, 16).unwrap();
        *sizes.entry(words.nth(3).unwrap()).or_default() += at(end) - at(start);
    }
    sizes.into_values().collect()
}

/// The colours without their last byte, which only the client's format uses.
fn digest(pixels: &[u8]) -> String {
    let mut hash = Sha256::new();
    for pixel in pixels.as_chunks::<4>().0 {
        hash.update(&pixel[..3]);
    }
    format!("{:x}", hash.finalize())
}

/// What `output` shows at a desktop rectangle since its last completed flip, in
/// its own pixels.
fn shown_at(
    backend: &SessionContentFixture,
    bounds: &[(OutputId, Rect)],
    output: OutputId,
    rect: Rect,
) -> Option<Vec<u8>> {
    let (_, place) = bounds.iter().find(|(id, _)| *id == output).unwrap();
    let frame = backend.shown(output)?;
    let scale = frame.size.width / place.width;
    assert_eq!(
        (frame.size.width, frame.size.height),
        (place.width * scale, place.height * scale)
    );
    let (x, y) = (rect.x - place.x, rect.y - place.y);
    assert!(x >= 0 && y >= 0 && x + rect.width <= place.width && y + rect.height <= place.height);
    let [x, y, width, height] = [x, y, rect.width, rect.height].map(|n| n * scale);
    let row = |line: i32| {
        let start = line as usize * frame.stride as usize + x as usize * 4;
        &frame.bytes[start..start + width as usize * 4]
    };
    Some((y..y + height).flat_map(row).copied().collect())
}

fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let mut desktop = Desktop::start(asked, leaf, client);
    while desktop.welcome.is_none() {
        desktop.poll();
    }
    let (output, picture) = desktop.first_picture();
    let image = picture.description();
    let (width, height) = (image.width_px as i32, image.height_px as i32);
    let pixels = picture.cpu_bytes().unwrap();
    assert_eq!(pixels.len(), (width * height * 4) as usize);
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
    let drawn = digest(pixels);
    drop(picture);
    while desktop.h.owner.work_area_bands().is_empty() {
        desktop.service();
    }
    let (_, place) = asked.bounds.iter().find(|(id, _)| *id == output).unwrap();
    let rect = Rect {
        width,
        height,
        ..*place
    };
    let presented = shown_at(&desktop.h.backend, &asked.bounds, output, rect).unwrap();
    for (other, _) in asked.bounds.iter().filter(|(id, _)| *id != output) {
        assert!(desktop.h.backend.shown(*other).is_none());
    }
    let (pid, members) = desktop.client();
    let sources = mapped_pictures(&pid);
    let destinations = mapped_pictures("self");
    let limits: ContentLimits = desktop
        .h
        .owner
        .with_service(desktop.key, |_, wire| {
            wire.content_limits().unwrap().clone()
        })
        .unwrap();
    let rows = with_bar(&mut desktop.h, desktop.key, |bar| {
        super::super::super::super::content::reconnect_fixture::told_outputs(&bar.content)
    });

    let at = target(&desktop.h.backend, output, None);
    desktop.click(at);
    let said = SAID.lock().unwrap().clone();
    let consumed = |here: bool| {
        let field = format!(" output={} ", output.raw());
        said.iter()
            .filter(|line| line.starts_with("sophia_shell_action_receipt "))
            .filter(|line| {
                line.contains(" status=acknowledged ") && line.ends_with("disposition=1")
            })
            .filter(|line| line.contains(&field) == here)
            .count()
    };
    let (revision, capabilities) = desktop.welcome.unwrap();
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "output_rows": rows, "sources": sources.len(),
            "bars": [{
                "output": output.raw(), "binding": 0, "source": 1,
                "width": width, "height": height,
                "picture": drawn, "presented": digest(&presented)}],
            "work_areas": desktop.work_areas(),
            "clicks": [{
                "at": [at.0, at.1], "output": output.raw(),
                "actions": consumed(true), "other_actions": consumed(false)}],
            "limits": {
                "resource": limits.max_resource_bytes, "staging": limits.max_staging_bytes,
                "resident": limits.max_resident_bytes,
                "retiring": limits.max_retiring_bytes, "places": null,
                "bar_sources": null, "bar_source_bytes": null},
            "extents": {"sources": sources, "destinations": destinations},
            "discovery": null, "popout": null, "held": null})
    ));
    desktop.finish();
}

#[test]
#[ignore = "requires both SDK clients, sophia-intake and a fresh /cg/lab in a disposable guest"]
fn guest_one_connection_serves_both_outputs() {
    crate::install_session_output(crate::SessionOutput::new(session_line, session_line)).unwrap();
    let asked = ready();
    for (leaf, (name, client)) in (1..).zip(CLIENTS) {
        if asked.scenario == "loss" {
            // Each client is launched twice, and a group serves one launch.
            loss::measure(&asked, 2 * leaf - 1, name, client);
        } else if asked.each_output() {
            #[cfg(all(
                feature = "experimental-output-host",
                not(feature = "experimental-combined-frame-job")
            ))]
            each::measure(&asked, leaf, name, client);
        } else {
            measure(&asked, leaf, name, client);
        }
    }
}

#[test]
fn a_childs_parent_is_this_process() {
    let mut child = std::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let found = parent(&child.id().to_string());
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(found, std::process::id().to_string());
}

#[test]
fn a_mapped_picture_is_counted_once_at_its_size() {
    // No other test maps one of this size.
    let size = (4 << 20) - 8192;
    let source = sophia_linux_peer::PixelSource::create(size).unwrap();
    let count = || {
        let all = mapped_pictures("self");
        all.iter().filter(|bytes| **bytes == size as u64).count()
    };
    assert_eq!(count(), 0);
    let view = source.secure().unwrap();
    assert_eq!(count(), 1);
    drop(view);
    assert_eq!(count(), 0);
}

/// The reader and the click: the right output, only after its flip, and the
/// right place for an output that does not start at zero.
#[test]
fn a_picture_is_read_and_clicked_at_its_place_after_the_flip() {
    for (places, scale) in [
        ([at(0, 0), at(64, 0)], 1),
        ([at(0, 0), at(0, 32)], 1),
        ([at(-64, -8), at(0, 0)], 1),
        ([at(0, 0), at(64, 8)], 2),
    ] {
        let mut heads = [LEFT, RIGHT].map(head);
        heads[1].scale = scale;
        heads[1].size.width *= scale as i32;
        heads[1].size.height *= scale as i32;
        for (output, other) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
            let bounds = [(LEFT, places[0]), (RIGHT, places[1])];
            let mut h = Harness::new();
            h.backend = SessionContentFixture::new(&heads)
                .unwrap()
                .with_viewports(&bounds);
            h.backend.keep_pictures();
            h.wm = Some(wm_on_both(output).1);
            let (key, mut peer) = pull_bar(&mut h);
            h.service_at(&heads, &bounds, ComponentPresentation::Active);
            facts(&mut h, key, &mut peer);
            allocate(&mut h, key, &mut peer, &heads, &bounds, (1, output));
            let _pixels = h.submit_panel(key, &mut peer, &heads, content_id(output), 1, 1);
            let place = bounds.iter().find(|(id, _)| *id == output).unwrap().1;
            assert!(shown_at(&h.backend, &bounds, output, place).is_none());
            h.backend.simulate_completion(output);
            assert!(h.backend.shown(other).is_none());
            let whole = shown_at(&h.backend, &bounds, output, place).unwrap();
            let lit = |pixel: &&[u8; 4]| pixel[..3] == [1, 2, 3];
            let count = whole.as_chunks::<4>().0.iter().filter(lit).count();
            // The peer's picture is one pixel, at the bar's own corner.
            let corner = Rect {
                width: 1,
                height: 1,
                ..place
            };
            let first = shown_at(&h.backend, &bounds, output, corner).unwrap();
            assert_eq!(
                (count, &first[..3]),
                (1, &[1, 2, 3][..]),
                "{output:?} {places:?}"
            );

            // The guest's own click, here as an Action for a made-up client.
            with_bar_shown(&mut h, key);
            h.owner
                .with_service(key, |_, t| wire::outcome(t, &mut peer, 1, 2))
                .unwrap();
            let (x, y) = target(&h.backend, output, None);
            assert!((place.x..place.x + place.width).contains(&x));
            assert!((place.y..place.y + place.height).contains(&y));
            route_click(&mut h, &heads, &bounds, (x, y));
            h.owner
                .with_service(key, |_, t| t.poll_io().unwrap())
                .unwrap();
            let record = h.owner.with_service(key, |_, t| wire::read(t, &mut peer).1);
            let ShellContentRecord::Action(action) = record.unwrap() else {
                panic!("an action")
            };
            assert_eq!((action.output, action.kind), (content_id(output), 1));
        }
    }
}
