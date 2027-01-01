//! Revision 22: one connection with a bar on both outputs. Session's own
//! content pass does the bindings, allocations, commits, popout and dismissal.
//! This body supplies only the flip, and the clicks.
use super::*;
use crate::live_session::metadata_shell::content::ContentNative;
use sophia_protocol::shell_r22::discovery;
use sophia_runtime::{OutputBindingKey, OutputBindingRow, OutputPullProbe};

#[path = "bar_matrix_capacity.rs"]
mod capacity;
#[path = "bar_matrix_change.rs"]
mod change;

#[path = "bar_matrix_layout.rs"]
mod layout;

#[path = "bar_matrix_lock.rs"]
mod lock;
#[path = "bar_matrix_mirror.rs"]
mod mirror;
#[path = "bar_matrix_pressure.rs"]
mod pressure;
#[path = "bar_matrix_move.rs"]
mod relocate;
#[path = "bar_matrix_unplug.rs"]
mod unplug;

/// The popout that the trial client opens.
const POPOUT: (i32, i32) = (200, 120);
/// A wrong extra answer has this long to arrive.
const QUIET: Duration = Duration::from_millis(150);
/// The held request must be let go well before Session gives up on its copy.
const HELD: Duration = Duration::from_millis(1500);

struct Bars {
    desktop: Desktop,
    /// Each new picture an output showed in its bar's place, as a digest.
    shown: [Vec<String>; 2],
    /// Each copy request seen in progress on a source, once.
    requests: [Vec<u64>; 2],
}

fn index(output: OutputId) -> usize {
    output.raw() as usize - 1
}

impl Bars {
    fn place(&self, output: OutputId) -> Rect {
        let bounds = &self.desktop.bounds;
        bounds.iter().find(|(id, _)| *id == output).unwrap().1
    }

    fn bar(&self, output: OutputId) -> Rect {
        Rect {
            height: i32::from(THICKNESS),
            ..self.place(output)
        }
    }

    fn transport(&mut self) -> &mut sophia_runtime::ShellComponentTransport {
        let key = self.desktop.key;
        self.desktop.h.owner.processes.guest_transport(key)
    }

    fn probe(&mut self) -> Option<OutputPullProbe> {
        self.transport().output_pull_probe()
    }

    /// One owner visit, Session's content pass, and a flip of what it queued.
    fn pass(&mut self) {
        self.pass_without(None);
    }

    /// The same, but this output's queued frame stays queued.
    fn pass_without(&mut self, unflipped: Option<OutputId>) {
        let desktop = &mut self.desktop;
        desktop.poll();
        content_pass(&mut desktop.h, desktop.key, &desktop.heads, &desktop.bounds);
        for output in [LEFT, RIGHT] {
            if unflipped == Some(output) || !self.desktop.h.backend.queued(output) {
                continue;
            }
            self.desktop.h.backend.simulate_submit(output);
            self.desktop.h.backend.simulate_completion(output);
            if self.desktop.h.backend.bar_pictures(output).is_empty() {
                continue;
            }
            let bar = digest(&self.pixels(output, self.bar(output)));
            let shown = &mut self.shown[index(output)];
            if shown.last() != Some(&bar) {
                shown.push(bar);
            }
        }
        // Outputs beyond the first two have no record of pictures here.
        let others = self.desktop.heads.iter().map(|head| head.id);
        for output in others.filter(|output| ![LEFT, RIGHT].contains(output)) {
            if self.desktop.h.backend.queued(output) {
                self.desktop.h.backend.simulate_submit(output);
                self.desktop.h.backend.simulate_completion(output);
            }
        }
        if let Some(probe) = self.probe() {
            for (seen, issued) in self.requests.iter_mut().zip(probe.issued) {
                if let Some(number) = issued
                    && seen.last() != Some(&number)
                {
                    seen.push(number);
                }
            }
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        self.until_without(what, None, done);
    }

    /// Meanwhile `output` gets no flip.
    fn until_held_back(&mut self, what: &str, output: OutputId, done: impl Fn(&mut Self) -> bool) {
        self.until_without(what, Some(output), done);
    }

    fn until_without(
        &mut self,
        what: &str,
        unflipped: Option<OutputId>,
        done: impl Fn(&mut Self) -> bool,
    ) {
        self.desktop.end = Instant::now() + LIMIT;
        while !done(self) {
            assert!(Instant::now() < self.desktop.end, "no {what}");
            self.pass_without(unflipped);
        }
    }

    fn quiet(&mut self) {
        let until = Instant::now() + QUIET;
        while Instant::now() < until {
            self.pass();
        }
    }

    fn pixels(&self, output: OutputId, rect: Rect) -> Vec<u8> {
        shown_at(&self.desktop.h.backend, &self.desktop.bounds, output, rect).unwrap()
    }

    /// Clicks that the client took on a target, by Session's own lines.
    fn taken(&self, output: OutputId, number: u64) -> usize {
        taken(&SAID.lock().unwrap(), output, number)
    }

    /// Every click that the client took on an output.
    fn taken_on(&self, output: OutputId) -> usize {
        self.taken(output, 1) + self.taken(output, 2)
    }

    /// Returns where it clicked and how many popouts the click dismissed.
    fn press(&mut self, output: OutputId, number: u64) -> ((i32, i32), usize) {
        let at = target(&self.desktop.h.backend, output, Some(number));
        (at, self.press_at(at))
    }

    fn press_at(&mut self, at: (i32, i32)) -> usize {
        let desktop = &mut self.desktop;
        route_click(&mut desktop.h, &desktop.heads, &desktop.bounds, at)
    }

    /// Popouts that an output shows.
    fn popouts(&self, output: OutputId) -> usize {
        let scenes = self.desktop.h.backend.runtime().input_projections();
        let scene = scenes.iter().find(|scene| scene.output == output).unwrap();
        scene.content.iter().map(|bar| bar.popouts.len()).sum()
    }

    /// A click on target 1 repaints that bar once.
    fn repaint(&mut self, output: OutputId) -> (i32, i32) {
        let (before, taken) = (self.shown[index(output)].len(), self.taken(output, 1));
        let (at, dismissed) = self.press(output, 1);
        assert_eq!(dismissed, 0);
        self.until("repaint after a click", |bars| {
            bars.shown[index(output)].len() > before && bars.taken(output, 1) > taken
        });
        at
    }

    fn hold(&mut self, source: u16, hold: bool) {
        self.transport().hold_output_pull(source, hold).unwrap();
    }
}

/// Session's own content pass for the bar, with the software target as its native.
fn content_pass(
    h: &mut Harness,
    key: ComponentConnectionKey,
    heads: &[HeadlessOutput],
    bounds: &[(OutputId, Rect)],
) {
    let root = crate::live_session::wm_root_bounds(bounds).unwrap();
    let Harness { owner, backend, .. } = h;
    owner
        .with_service(key, |service, wire| {
            let ShellComponentService::Bar(bar) = service else {
                panic!("panel")
            };
            let (runtime, scene, target) = backend.content_parts();
            let native = ContentNative::ordinary(Some(target));
            bar.service_content_on(wire, runtime, scene, native, heads, bounds, root)
                .unwrap();
            let scenes = runtime.input_projections();
            bar.service_actions_from(wire, scenes.iter().flat_map(|s| &s.content))
                .unwrap();
        })
        .unwrap();
}

fn taken(said: &[String], output: OutputId, number: u64) -> usize {
    let fields = [
        " status=acknowledged ".into(),
        format!(" output={} ", output.raw()),
        format!(" target_id={number} "),
    ];
    said.iter()
        .filter(|line| line.starts_with("sophia_shell_action_receipt "))
        .filter(|line| line.ends_with(" disposition=1"))
        .filter(|line| fields.iter().all(|field| line.contains(field.as_str())))
        .count()
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    match asked.scenario.as_str() {
        "fixed" => fixed(asked, leaf, name, client),
        "change" => change::measure(asked, leaf, name, client),
        "layout" => layout::measure(asked, leaf, name, client),
        "move" => relocate::measure(asked, leaf, name, client),
        "lock" => lock::measure(asked, leaf, name, client),
        "mirror" => mirror::measure(asked, leaf, name, client),
        "pressure" => pressure::measure(asked, leaf, name, client),
        "capacity" => capacity::measure(asked, leaf, name, client),
        "unplug" => unplug::measure(asked, leaf, name, client),
        other => panic!("{other}"),
    }
}

fn fixed(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let mut bars = Bars {
        desktop: Desktop::start(asked, leaf, client),
        shown: Default::default(),
        requests: Default::default(),
    };
    while bars.desktop.welcome.is_none() {
        bars.desktop.poll();
    }
    bars.until("bar on both outputs", |bars| {
        bars.shown.iter().all(|shown| !shown.is_empty())
            && bars.desktop.h.owner.work_area_bands().len() == 2
    });
    bars.quiet();
    assert_eq!(bars.desktop.allocated().len(), 2);

    let desktop = &mut bars.desktop;
    let (rows, limits): (Vec<_>, ContentLimits) = desktop
        .h
        .owner
        .with_service(desktop.key, |_, wire| {
            let bound = wire.content_output_bindings().unwrap().rows.iter();
            let bound = bound.map(|row| match row {
                OutputBindingRow::Bound(key) => *key,
                other => panic!("{other:?}"),
            });
            (bound.collect(), wire.content_limits().unwrap().clone())
        })
        .unwrap();
    let source = |output: OutputId| {
        let row = rows.iter().find(|row| row.output.id == output.raw());
        row.unwrap().source
    };
    let first: Vec<_> = [LEFT, RIGHT]
        .map(|output| {
            let pictures = bars.desktop.h.backend.bar_pictures(output);
            let [(_, picture)] = pictures.as_slice() else {
                panic!("one picture expected")
            };
            let image = picture.description();
            let pixels = picture.cpu_bytes().unwrap();
            assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
            let row = rows.iter().find(|row| row.output.id == output.raw());
            let shown = digest(&bars.pixels(output, bars.bar(output)));
            serde_json::json!({
                "output": output.raw(), "binding": row.unwrap().binding_generation,
                "source": source(output), "width": image.width_px, "height": image.height_px,
                "picture": digest(pixels), "presented": shown})
        })
        .into();
    let (pid, members) = bars.desktop.client();
    let (sources, destinations) = (mapped_pictures(&pid), mapped_pictures("self"));
    let work_areas = bars.desktop.work_areas();
    let probe = bars.probe().unwrap();
    assert_eq!(probe.source_bytes.to_vec(), sources);
    assert_eq!(
        probe.destination_bytes.iter().sum::<u64>(),
        destinations.iter().sum::<u64>()
    );
    let bytes = probe.first_discovery.unwrap();
    let read = discovery::decode(&bytes, false).unwrap();
    assert_eq!(read.grant, probe.grant);

    // Each bar alone. The other one must not hear of it.
    let clicks: Vec<_> = [(LEFT, RIGHT), (RIGHT, LEFT)]
        .map(|(output, other)| {
            let before = (bars.taken_on(output), bars.taken_on(other));
            let at = bars.repaint(output);
            bars.quiet();
            serde_json::json!({
                "at": [at.0, at.1], "output": output.raw(),
                "actions": bars.taken_on(output) - before.0,
                "other_actions": bars.taken_on(other) - before.1})
        })
        .into();

    // One copy for output 1 waits while output 2 goes on.
    let slot = usize::from(source(LEFT)) - 1;
    let settled = bars.probe().unwrap().settled[slot];
    let (shown, requests) = (
        bars.shown.each_ref().map(Vec::len),
        bars.requests[slot].len(),
    );
    bars.hold(source(LEFT), true);
    bars.press(LEFT, 1);
    bars.until("copy request for output 1", |bars| {
        bars.requests[slot].len() > requests
    });
    let held = Instant::now();
    bars.repaint(RIGHT);
    bars.repaint(RIGHT);
    let waiting = bars.probe().unwrap();
    assert!(waiting.held[slot] && waiting.issued[slot].is_some());
    assert_eq!(waiting.settled[slot], settled);
    let during = bars.shown.each_ref().map(Vec::len);
    bars.hold(source(LEFT), false);
    assert!(held.elapsed() < HELD, "held for {:?}", held.elapsed());
    bars.until("picture after the held copy", |bars| {
        bars.shown[0].len() > during[0]
    });
    bars.quiet();
    let held = serde_json::json!({
        "output": 1, "requests": bars.requests[slot].len() - requests,
        "shown": during[0] - shown[0], "other_shown": during[1] - shown[1],
        "settled": bars.probe().unwrap().settled[slot] - settled,
        "shown_after": bars.shown[0].len() - during[0]});

    // The popout of bar 1, then a press on bar 2.
    let still = bars.shown.each_ref().map(Vec::len);
    bars.press(LEFT, 2);
    bars.until("popout on output 1", |bars| bars.popouts(LEFT) == 1);
    bars.quiet();
    assert_eq!(bars.popouts(RIGHT), 0);
    let pictures = bars.desktop.h.backend.bar_pictures(LEFT);
    let [_, (at, picture)] = pictures.as_slice() else {
        panic!("a bar and its popout expected")
    };
    assert_eq!((at.width, at.height), POPOUT);
    let place = bars.place(LEFT);
    let rect = Rect {
        x: place.x + at.x,
        y: place.y + at.y,
        ..*at
    };
    let drawn = digest(picture.cpu_bytes().unwrap());
    let presented = digest(&bars.pixels(LEFT, rect));
    drop(pictures);
    let before = bars.taken_on(RIGHT);
    let (_, dismissed) = bars.press(RIGHT, 1);
    // The client retires the picture first. Either side may end the allocation.
    bars.until("end of the popout", |bars| {
        bars.popouts(LEFT) == 0 && bars.desktop.allocated().len() == 2
    });
    bars.quiet();
    // Neither bar changed for the popout.
    assert_eq!(bars.shown.each_ref().map(Vec::len), still);
    let popout = serde_json::json!({
        "parent": 1, "pressed": 2, "dismissed": dismissed,
        "actions": bars.taken_on(RIGHT) - before,
        "width": POPOUT.0, "height": POPOUT.1, "picture": drawn, "presented": presented});

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "output_rows": rows.len(), "sources": sources.len(),
            "bars": first, "work_areas": work_areas, "clicks": clicks,
            "limits": {
                "resource": limits.max_resource_bytes, "staging": limits.max_staging_bytes,
                "resident": limits.max_resident_bytes, "retiring": limits.max_retiring_bytes,
                "places": limits.max_live_resources,
                "bar_sources": probe.source_bytes.len(),
                "bar_source_bytes": probe.source_bytes[0]},
            "extents": {"sources": sources, "destinations": destinations},
            "discovery": {
                "asked": probe.first_discovery_count, "bytes": bytes.len(),
                "rows": read.targets.len(), "grant": read.grant.content_grant_epoch,
                "channel": read.channel},
            "popout": popout, "held": held})
    ));
    bars.desktop.finish();
}

#[test]
fn only_a_taken_click_on_that_target_counts() {
    let line = |status: &str, output: u64, target: u64, disposition: u16| {
        format!(
            "sophia_shell_action_receipt schema=1 status={status} output={output} \
             target_id={target} action=1 disposition={disposition}"
        )
    };
    let said = [
        line("acknowledged", 1, 1, 1),
        line("issued", 1, 1, 1),
        line("acknowledged", 1, 1, 2),
        line("acknowledged", 2, 1, 1),
        line("acknowledged", 1, 2, 1),
        line("acknowledged", 1, 0, 1),
        line("acknowledged", 11, 11, 1),
    ];
    assert_eq!(taken(&said, LEFT, 1), 1);
    assert_eq!(taken(&said, LEFT, 2), 1);
    assert_eq!(taken(&said, RIGHT, 1), 1);
    assert_eq!(taken(&said, RIGHT, 2), 0);
}

/// The same pass the guest uses, with a made-up client and one bar.
#[test]
fn sessions_own_pass_puts_a_picture_on_the_software_target() {
    let heads = [LEFT, RIGHT].map(head);
    let bounds = [(LEFT, at(0, 0)), (RIGHT, at(64, 0))];
    for (output, other) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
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
        let _pixels = wire::upload_sealed(
            &mut wire::Component(&mut h.owner, key),
            &mut peer,
            content_id(output),
            RESOURCE,
            1,
            (1, 1),
            &[1, 2, 3, 255],
        );
        h.owner
            .with_service(key, |_, t| {
                wire::pending_candidate_on(t, &mut peer, 1, content_id(output), 1, RESOURCE);
            })
            .unwrap();
        assert!(!h.backend.queued(output));
        content_pass(&mut h, key, &heads, &bounds);
        // A bar's first picture repaints every output, but only its own has one.
        assert!(h.backend.queued(output));
        assert!(h.backend.bar_pictures(other).is_empty());
        let pictures = h.backend.bar_pictures(output);
        let [(place, picture)] = pictures.as_slice() else {
            panic!("one picture expected")
        };
        assert_eq!((place.x, place.y, place.width, place.height), (0, 0, 1, 1));
        assert_eq!(picture.cpu_bytes().unwrap(), [1, 2, 3, 255]);
        h.backend.simulate_submit(output);
        h.backend.simulate_completion(output);
        let (_, screen) = bounds.iter().find(|(id, _)| *id == output).unwrap();
        let corner = Rect {
            width: 1,
            height: 1,
            ..*screen
        };
        let shown = shown_at(&h.backend, &bounds, output, corner).unwrap();
        assert_eq!(shown[..3], [1, 2, 3]);
        content_pass(&mut h, key, &heads, &bounds);
        h.owner
            .with_service(key, |_, t| {
                wire::outcome(t, &mut peer, 1, 1);
                wire::outcome(t, &mut peer, 1, 2);
            })
            .unwrap();
    }
}
