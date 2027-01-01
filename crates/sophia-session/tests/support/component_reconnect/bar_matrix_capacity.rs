//! Four outputs and two sources. Output 2 has a scale that placement refuses,
//! and it comes before output 3, so a source is still free when it is refused.
//! Output 4 could have a bar, but no source is left. Session decides all of
//! this. Supplied: the outputs, the flips and the clicks.
use super::*;
use sophia_runtime::UnboundReason;

/// With the bars of the two outputs that Session can serve.
const BOUND: [OutputId; 2] = [LEFT, OutputId::from_raw(3)];
/// Output 2 is at this scale and has an odd width.
const SCALE: u32 = 2;

/// The two sizes of `asked`, each once with a bar and once without.
fn four(asked: &Request) -> Request {
    let [first, second] = asked.heads[..] else {
        panic!("two sizes expected")
    };
    let mut refused = second;
    refused.size.width |= 1;
    refused.scale = SCALE;
    let heads: Vec<_> = (1..)
        .zip([first, refused, second, first])
        .map(|(id, head)| HeadlessOutput {
            id: OutputId::from_raw(id),
            ..head
        })
        .collect();
    let mut bounds = crate::live_session::wm_output_bounds(&heads);
    if asked.bounds[1].1.y != 0 {
        let mut y = 0;
        for (_, place) in &mut bounds {
            (place.x, place.y) = (0, y);
            y += place.height;
        }
    }
    Request {
        heads,
        bounds,
        ..asked.clone()
    }
}

/// The left half of a bar's place, which is its target 1 if there is a bar.
fn point(bars: &Bars, output: OutputId) -> (i32, i32) {
    let bar = bars.bar(output);
    (bar.x + bar.width / 2 / 2, bar.y + bar.height / 2)
}

/// What the bar on an output drew, and what its place shows since the last flip.
fn pictures(bars: &Bars, output: OutputId) -> Option<[String; 2]> {
    let backend = &bars.desktop.h.backend;
    let pictures = backend.bar_pictures(output);
    let (_, picture) = pictures.first()?;
    backend.shown(output)?;
    let drawn = digest(picture.cpu_bytes().unwrap());
    Some([drawn, digest(&bars.pixels(output, bars.bar(output)))])
}

fn ready(bars: &mut Bars) -> bool {
    bars.desktop.h.owner.work_area_bands().len() == BOUND.len()
        && BOUND.iter().all(|output| {
            pictures(bars, *output).is_some_and(|[drawn, presented]| drawn == presented)
        })
}

/// What Session published, holds and shows, for every output.
fn state(bars: &mut Bars) -> serde_json::Value {
    let key = bars.desktop.key;
    let published = bars.desktop.h.owner.with_service(key, |_, wire| {
        wire.content_output_bindings().unwrap().rows.clone()
    });
    let mut rows = published.unwrap();
    rows.sort_by_key(|row| row.output().id);
    let rows: Vec<_> = rows
        .iter()
        .map(|row| match row {
            OutputBindingRow::Bound(key) => serde_json::json!({
                "output": key.output.id, "binding": key.binding_generation,
                "source": key.source}),
            OutputBindingRow::Unbound(output, reason) => {
                let reason = match reason {
                    UnboundReason::UnsupportedScale => 1,
                    UnboundReason::AllBound => 2,
                    other => panic!("{other:?}"),
                };
                serde_json::json!({"output": output.id, "reason": reason})
            }
            other => panic!("{other:?}"),
        })
        .collect();
    let mut allocated = bars.desktop.allocated();
    allocated.sort_by_key(|row| row.output.id);
    let allocated: Vec<_> = (allocated.iter())
        .map(|row| [row.output.id, row.allocation.id, row.allocation.generation])
        .collect();
    let mut reserved: Vec<_> = (bars.desktop.h.owner.work_area_bands().iter())
        .map(|band| band.output.raw())
        .collect();
    reserved.sort_unstable();
    let heads = bars.desktop.heads.clone();
    let shown: Vec<_> = heads
        .iter()
        .flat_map(|head| {
            let pictures = bars.desktop.h.backend.bar_pictures(head.id);
            let sizes = pictures.iter().map(|(_, picture)| {
                let image = picture.description();
                (image.width_px, image.height_px)
            });
            sizes.map(|size| (head.id, size)).collect::<Vec<_>>()
        })
        .collect();
    let shown: Vec<_> = shown
        .into_iter()
        .map(|(output, (width, height))| {
            let [picture, presented] = pictures(bars, output).unwrap();
            serde_json::json!({
                "output": output.raw(), "width": width, "height": height,
                "picture": picture, "presented": presented})
        })
        .collect();
    serde_json::json!({
        "rows": rows, "allocations": allocated, "reserved": reserved, "bars": shown,
        "work_areas": bars.desktop.work_areas()})
}

/// One click where target 1 is or would be, and the actions for each output.
fn clicked(bars: &mut Bars, output: OutputId) -> serde_json::Value {
    let heads = bars.desktop.heads.clone();
    let taken = |bars: &Bars| -> Vec<_> { heads.iter().map(|h| bars.taken_on(h.id)).collect() };
    let (before, old) = (taken(bars), pictures(bars, output));
    let at = point(bars, output);
    assert_eq!(bars.press_at(at), 0);
    if old.is_some() {
        bars.until("repaint after a click", |bars| {
            pictures(bars, output) != old && ready(bars)
        });
    }
    bars.quiet();
    let after = taken(bars);
    let actions: Vec<_> = after.iter().zip(&before).map(|(a, b)| a - b).collect();
    serde_json::json!({"output": output.raw(), "at": [at.0, at.1], "actions": actions})
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let asked = four(asked);
    let mut bars = Bars {
        desktop: Desktop::start(&asked, leaf, client),
        shown: Default::default(),
        requests: Default::default(),
    };
    while bars.desktop.welcome.is_none() {
        bars.desktop.poll();
    }
    bars.until("bars on both outputs with a source", ready);
    bars.quiet();
    let (pid, members) = bars.desktop.client();
    let outputs: Vec<_> = (asked.heads.iter().zip(&asked.bounds))
        .map(|(head, (_, place))| {
            serde_json::json!({
                "id": head.id.raw(), "x": place.x, "y": place.y, "width": place.width,
                "height": place.height, "scale": head.scale,
                "pixels": [head.size.width, head.size.height]})
        })
        .collect();
    let before = state(&mut bars);
    let clicks: Vec<_> = (asked.heads.iter())
        .map(|head| clicked(&mut bars, head.id))
        .collect();
    let after = state(&mut bars);

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "outputs": outputs, "ready": before, "clicks": clicks, "clicked": after})
    ));
    bars.desktop.finish();
}

/// The same desktop with a made-up bar on output 1.
#[test]
fn a_click_where_an_output_has_no_bar_reaches_nobody() {
    let sizes = [(64, 64), (80, 64)];
    for second in [at(64, 0), at(0, 64)] {
        let heads = [LEFT, RIGHT].map(head);
        let mut asked = Request {
            scenario: "capacity".into(),
            profile: "base".into(),
            heads: heads.into(),
            bounds: vec![(LEFT, at(0, 0)), (RIGHT, second)],
        };
        for (head, (width, height)) in asked.heads.iter_mut().zip(sizes) {
            head.size = Size { width, height };
        }
        let Request { heads, bounds, .. } = four(&asked);
        assert_eq!(heads[1].size.width % SCALE as i32, 1);
        for (n, (_, place)) in bounds.iter().enumerate() {
            let apart = |(_, other): &(_, Rect)| {
                place.x + place.width <= other.x || place.y + place.height <= other.y
            };
            assert!(bounds[n + 1..].iter().all(apart));
        }
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(&heads)
            .unwrap()
            .with_viewports(&bounds);
        h.backend.keep_pictures();
        h.wm = Some(wm_on_both(LEFT).1);
        let (key, mut peer) = pull_bar(&mut h);
        h.service_at(&heads, &bounds, ComponentPresentation::Active);
        facts(&mut h, key, &mut peer);
        allocate(&mut h, key, &mut peer, &heads, &bounds, (1, LEFT));
        show(&mut h, key, &mut peer, &heads, LEFT);
        // The first bar repaints every output, and each must complete its flip.
        for head in &heads[1..] {
            assert!(h.backend.queued(head.id));
            h.backend.simulate_submit(head.id);
            h.backend.simulate_completion(head.id);
            assert_eq!(h.backend.shown(head.id).unwrap().size, head.size);
            assert!(h.backend.bar_pictures(head.id).is_empty());
        }
        let mut heard = |h: &mut Harness| {
            let until = Instant::now() + Duration::from_millis(100);
            while Instant::now() < until {
                h.owner
                    .with_service(key, |_, t| {
                        t.service_owner_turn().unwrap();
                        t.poll_io().unwrap();
                    })
                    .unwrap();
                if let Some((_, record)) = peer.poll_content().unwrap() {
                    return Some(record);
                }
            }
            None
        };
        while heard(&mut h).is_some() {}
        for (_, place) in &bounds[1..] {
            let corner = (place.x + 1, place.y + 1);
            assert_eq!(route_click(&mut h, &heads, &bounds, corner), 0);
            assert!(heard(&mut h).is_none());
        }
        // The same wait is long enough for a click that does reach the bar.
        let there = target(&h.backend, LEFT, None);
        route_click(&mut h, &heads, &bounds, there);
        let Some(ShellContentRecord::Action(action)) = heard(&mut h) else {
            panic!("an action")
        };
        assert_eq!((action.output, action.kind), (content_id(LEFT), 1));
    }
}
