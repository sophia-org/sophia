//! Two outputs of different scales that are offset and do not touch. The profile
//! puts output 1 left of and above zero. Session's own layout code moves the
//! origin. One launch of each client covers all of it.
use super::*;
use crate::live_session::output_realization::OutputPolicyLayout;
use sophia_backend_live::{
    LibdrmNativeOutputCapability, LibdrmNativeOutputTiming, LibdrmNativeVrrPropertyDiscoveryStatus,
};
use sophia_config::{
    ConfigDigest, ConfigGeneration, DesktopNamedOutputCandidate, DesktopOutputAvailability,
    DesktopOutputCandidate, reconcile_desktop_output_candidate,
};

/// Between the outputs, and between their edges, in logical pixels.
const GAP: i32 = 40;
/// Output 2 is at this scale.
const SCALE: u32 = 2;

/// The sizes of `asked` are physical. Returns where the profile puts each output.
fn arrange(asked: &Request) -> (Request, [(i32, i32); 2]) {
    let mut heads = asked.heads.clone();
    let [first, second] = &mut heads[..] else {
        panic!("two outputs expected")
    };
    second.scale = SCALE;
    let (size, scale) = (second.size, SCALE as i32);
    assert!(size.width % scale == 0 && size.height % scale == 0);
    // Its popout must fit below its bar.
    assert!(size.width >= POPOUT.0 * scale);
    assert!(size.height >= (POPOUT.1 + i32::from(THICKNESS)) * scale);
    let vertical = asked.bounds[1].1.y != 0;
    let profile = if vertical {
        [(-GAP, -(first.size.height + GAP)), (0, 0)]
    } else {
        [(-(first.size.width + GAP), -GAP), (0, 0)]
    };
    let asked = Request {
        profile: asked.profile.clone(),
        bounds: normalized(&heads, profile),
        heads,
    };
    (asked, profile)
}

/// Where Session puts the outputs for a profile that names these positions.
fn normalized(heads: &[HeadlessOutput], profile: [(i32, i32); 2]) -> Vec<(OutputId, Rect)> {
    let capabilities: Vec<_> = heads
        .iter()
        .map(|head| {
            let size = [head.size.width, head.size.height].map(|side| side as u32);
            let mode = LibdrmNativeOutputTiming::new(size[0], size[1], 60_000);
            LibdrmNativeOutputCapability::new(
                head.id,
                head.id.raw() as u32,
                format!("DP-{}", head.id.raw()),
                [mode],
                Some(mode),
                mode,
                LibdrmNativeVrrPropertyDiscoveryStatus::Unsupported,
            )
            .unwrap()
            .bind_head(sophia_engine::RenderHeadId::from_raw(head.id.raw()))
            .unwrap()
        })
        .collect();
    let named = capabilities
        .iter()
        .zip(profile)
        .map(|(output, at)| DesktopNamedOutputCandidate {
            policy_key: None,
            connector: output.connector_key().into(),
            mode: None,
            scale: None,
            position: Some(at),
            transform: None,
            enabled: Some(true),
            focus_at_startup: None,
            vrr: None,
            mirror_fit: None,
            mirror: Vec::new(),
        });
    let profile = DesktopOutputCandidate {
        generation: ConfigGeneration::INITIAL,
        digest: ConfigDigest::new([1; 32]),
        inherit_sophia: true,
        availability: DesktopOutputAvailability::Strict,
        fallback_policy_key: None,
        named: named.collect(),
    };
    let topology =
        crate::desktop_output_topology::project_native_output_topology(&capabilities, heads)
            .unwrap();
    let realization = reconcile_desktop_output_candidate(&profile, &topology).unwrap();
    // A profile without a mirror gets this mapping.
    let mapping = sophia_protocol::OutputHeadMapping::Fit;
    let layout = OutputPolicyLayout::prepare(&realization, &capabilities, heads, mapping).unwrap();
    let mut bounds = layout.bounds;
    bounds.sort_by_key(|(output, _)| output.raw());
    bounds
}

/// Its digest, its size and the digest of what the output shows in its place.
fn shown_picture(
    bars: &Bars,
    scale: i32,
    output: OutputId,
    surface: usize,
) -> (String, [i32; 2], String) {
    let pictures = bars.desktop.h.backend.bar_pictures(output);
    assert_eq!(pictures.len(), surface + 1);
    let (at, picture) = &pictures[surface];
    let place = bars.place(output);
    let rect = Rect {
        x: place.x + at.x / scale,
        y: place.y + at.y / scale,
        width: at.width / scale,
        height: at.height / scale,
    };
    let (image, pixels) = (picture.description(), picture.cpu_bytes().unwrap());
    let size = [image.width_px as i32, image.height_px as i32];
    assert_eq!(size, [at.width, at.height]);
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
    (digest(pixels), size, digest(&bars.pixels(output, rect)))
}

fn scale(asked: &Request, output: OutputId) -> i32 {
    asked.heads[index(output)].scale as i32
}

fn popouts(bars: &Bars) -> [usize; 2] {
    let scenes = bars.desktop.h.backend.runtime().input_projections();
    [LEFT, RIGHT].map(|output| {
        let scene = scenes.iter().find(|scene| scene.output == output).unwrap();
        scene.content.iter().map(|bar| bar.popouts.len()).sum()
    })
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let (asked, profile) = arrange(asked);
    let mut bars = Bars {
        desktop: Desktop::start(&asked, leaf, client),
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
    let rows = desktop
        .h
        .owner
        .with_service(desktop.key, |_, wire| {
            wire.content_output_bindings().unwrap().rows.clone()
        })
        .unwrap();
    let first: Vec<_> = [LEFT, RIGHT]
        .map(|output| {
            let bound = rows.iter().find_map(|row| match row {
                OutputBindingRow::Bound(key) if key.output.id == output.raw() => Some(key),
                _ => None,
            });
            let bound = bound.unwrap();
            let (picture, [width, height], presented) =
                shown_picture(&bars, scale(&asked, output), output, 0);
            serde_json::json!({
                "output": output.raw(), "binding": bound.binding_generation,
                "source": bound.source, "width": width, "height": height,
                "picture": picture, "presented": presented})
        })
        .into();
    let work_areas = bars.desktop.work_areas();
    let (_, members) = bars.desktop.client();

    // Each target alone. The last one opens the popout of output 2. At its scale
    // that point would be on target 1 if pixels were taken for logical units.
    let clicks: Vec<_> = [(LEFT, RIGHT, 1), (RIGHT, LEFT, 1), (RIGHT, LEFT, 2)]
        .map(|(output, other, number)| {
            let before = (bars.taken(output, number), bars.taken_on(other));
            let all = bars.taken_on(output);
            let (at, dismissed) = if number == 1 {
                (bars.repaint(output), 0)
            } else {
                bars.press(output, number)
            };
            assert_eq!(dismissed, 0);
            if number == 2 {
                bars.until("popout on output 2", |bars| popouts(bars) == [0, 1]);
            }
            bars.quiet();
            let actions = bars.taken(output, number) - before.0;
            assert_eq!(bars.taken_on(output) - all, actions, "another target");
            serde_json::json!({
                "at": [at.0, at.1], "output": output.raw(), "target": number,
                "actions": actions, "other_actions": bars.taken_on(other) - before.1})
        })
        .into();

    let (picture, [width, height], presented) =
        shown_picture(&bars, scale(&asked, RIGHT), RIGHT, 1);
    let still = bars.shown.each_ref().map(Vec::len);
    let before = bars.taken_on(LEFT);
    let (_, dismissed) = bars.press(LEFT, 1);
    bars.until("end of the popout", |bars| {
        popouts(bars) == [0, 0] && bars.desktop.allocated().len() == 2
    });
    bars.quiet();
    assert_eq!(bars.shown.each_ref().map(Vec::len), still);
    let popout = serde_json::json!({
        "parent": 2, "pressed": 1, "dismissed": dismissed,
        "actions": bars.taken_on(LEFT) - before,
        "width": width, "height": height, "picture": picture, "presented": presented});

    let outputs: Vec<_> = asked
        .heads
        .iter()
        .zip(&asked.bounds)
        .zip(profile)
        .map(|((head, (output, at)), profile)| {
            assert_eq!(head.id, *output);
            serde_json::json!({
                "output": output.raw(), "scale": head.scale,
                "pixels": [head.size.width, head.size.height],
                "asked": [profile.0, profile.1],
                "bounds": [at.x, at.y, at.width, at.height]})
        })
        .collect();
    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "scenario": "layout", "client": name, "launches": bars.desktop.launches,
            "processes": members.len(), "revision": revision,
            "capabilities": format!("{capabilities:#x}"), "thickness": THICKNESS,
            "outputs": outputs, "bars": first, "work_areas": work_areas,
            "clicks": clicks, "popout": popout})
    ));
    bars.desktop.finish();
}

fn example(vertical: bool) -> Request {
    let heads = [(LEFT, 640, 360), (RIGHT, 800, 600)].map(|(id, width, height)| HeadlessOutput {
        id,
        size: Size { width, height },
        scale: 1,
    });
    let mut bounds = crate::live_session::wm_output_bounds(&heads);
    if vertical {
        (bounds[1].1.x, bounds[1].1.y) = (0, 360);
    }
    Request {
        profile: "base".into(),
        heads: heads.into(),
        bounds,
    }
}

#[test]
fn session_moves_the_origin_and_keeps_the_gap() {
    for (vertical, profile, second) in [
        (false, (-680, -40), (680, 40)),
        (true, (-40, -400), (40, 400)),
    ] {
        let (asked, positions) = arrange(&example(vertical));
        assert_eq!(positions, [profile, (0, 0)]);
        let rect = |(x, y), width, height| Rect {
            x,
            y,
            width,
            height,
        };
        let wanted = [
            (LEFT, rect((0, 0), 640, 360)),
            (RIGHT, rect(second, 400, 300)),
        ];
        assert_eq!(asked.bounds, wanted);
    }
}

/// The reader and the click on a made-up bar, at both scales.
#[test]
fn a_scaled_bar_is_read_and_clicked_at_its_own_place() {
    for (output, place) in [(LEFT, (0, 0)), (RIGHT, (680, 40))] {
        let (asked, _) = arrange(&example(false));
        let (heads, bounds) = (&asked.heads, &asked.bounds);
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(heads)
            .unwrap()
            .with_viewports(bounds);
        h.backend.keep_pictures();
        h.wm = Some(wm_on_both(output).1);
        let (key, mut peer) = pull_bar(&mut h);
        h.service_at(heads, bounds, ComponentPresentation::Active);
        facts(&mut h, key, &mut peer);
        let granted = allocate(&mut h, key, &mut peer, heads, bounds, (1, output));
        let scale = scale(&asked, output);
        assert_eq!(granted.logical.width * scale as u32, granted.pixel.width);
        let _pixels = h.submit_panel(key, &mut peer, heads, content_id(output), 1, 1);
        h.backend.simulate_completion(output);
        let bar = Rect {
            x: place.0,
            y: place.1,
            width: 2,
            height: 2,
        };
        // One pixel of the output, also where a logical one is two wide.
        let shown = shown_at(&h.backend, bounds, output, bar).unwrap();
        let pixels = shown.as_chunks::<4>().0;
        assert_eq!(pixels.len() as i32, (2 * scale).pow(2));
        let lit = |pixel: &&[u8; 4]| pixel[..3] == [1, 2, 3];
        assert_eq!(pixels.iter().filter(lit).count(), 1);
        assert_eq!(pixels[0][..3], [1, 2, 3]);
        with_bar_shown(&mut h, key);
        h.owner
            .with_service(key, |_, t| wire::outcome(t, &mut peer, 1, 2))
            .unwrap();
        let at = target(&h.backend, output, None);
        assert!((place.0..place.0 + 2).contains(&at.0) && (place.1..place.1 + 2).contains(&at.1));
        route_click(&mut h, heads, bounds, at);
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
