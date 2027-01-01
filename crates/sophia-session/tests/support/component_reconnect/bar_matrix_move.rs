//! Revision 22 while output 2 moves and Session's own list of outputs is
//! reversed. The positions are Session's alone, so nothing is published, and no
//! binding or allocation changes. The bars, their clicks and work areas follow.
use super::*;

/// Right of and below where output 2 starts.
const BY: i32 = 40;

type Arrangement = (&'static str, Vec<HeadlessOutput>, Vec<(OutputId, Rect)>);

/// In `back` the point where output 2 had its target before is inside output 2
/// and below its bar. Any other way the pointer would be put on a new bar,
/// because a point outside all outputs goes to the nearest one.
fn arrangements(asked: &Request) -> [Arrangement; 4] {
    let (heads, first) = (asked.heads.clone(), asked.bounds.clone());
    let mut moved = first.clone();
    moved[1].1.x += BY;
    moved[1].1.y += BY;
    let reversed = |rows: &[(OutputId, Rect)]| rows.iter().rev().copied().collect::<Vec<_>>();
    let swapped: Vec<_> = heads.iter().rev().copied().collect();
    [
        ("start", heads.clone(), first.clone()),
        ("moved", heads, moved.clone()),
        ("reversed", swapped.clone(), reversed(&moved)),
        ("back", swapped, reversed(&first)),
    ]
}

/// One click and the actions that each client bar took for it.
fn clicked(bars: &mut Bars, click: impl FnOnce(&mut Bars) -> (i32, i32)) -> serde_json::Value {
    let taken = |bars: &Bars| [LEFT, RIGHT].map(|output| bars.taken_on(output));
    let before = taken(bars);
    let at = click(bars);
    bars.quiet();
    let after = taken(bars);
    serde_json::json!({
        "at": [at.0, at.1], "actions": [after[0] - before[0], after[1] - before[1]]})
}

fn point(click: &serde_json::Value) -> (i32, i32) {
    let at = |n: usize| click["at"][n].as_i64().unwrap() as i32;
    (at(0), at(1))
}

/// What Session has and shows after the clicks of a step.
fn step(bars: &mut Bars, name: &str, clicks: Vec<serde_json::Value>) -> serde_json::Value {
    let outputs: Vec<_> = (bars.desktop.heads.iter())
        .map(|head| {
            let place = bars.place(head.id);
            serde_json::json!({
                "id": head.id.raw(), "x": place.x, "y": place.y,
                "width": place.width, "height": place.height, "scale": head.scale})
        })
        .collect();
    let key = bars.desktop.key;
    let published = bars.desktop.h.owner.with_service(key, |_, wire| {
        wire.content_output_bindings().unwrap().clone()
    });
    let published = published.unwrap();
    let ids: Vec<_> = published.rows.iter().map(|row| row.output().id).collect();
    let shown = [LEFT, RIGHT].map(|output| {
        let mut keys = published.rows.iter().filter_map(change::bound);
        let key = keys.find(|key| key.output.id == output.raw()).unwrap();
        let pictures = bars.desktop.h.backend.bar_pictures(output);
        let [(_, picture)] = pictures.as_slice() else {
            panic!("one picture expected after {name}")
        };
        let image = picture.description();
        serde_json::json!({
            "output": output.raw(), "binding": key.binding_generation, "source": key.source,
            "width": image.width_px, "height": image.height_px,
            "picture": digest(picture.cpu_bytes().unwrap()),
            "presented": digest(&bars.pixels(output, bars.bar(output)))})
    });
    // These come in the order of Session's list.
    let areas = bars.desktop.work_areas();
    let mut areas: Vec<_> = bars.desktop.bounds.iter().zip(areas).collect();
    areas.sort_by_key(|((output, _), _)| output.raw());
    let areas: Vec<_> = areas.into_iter().map(|(_, area)| area).collect();
    let mut allocated = bars.desktop.allocated();
    allocated.retain(|row| row.role == 1);
    allocated.sort_by_key(|row| row.output.id);
    let allocated: Vec<_> = (allocated.iter())
        .map(|row| [row.allocation.id, row.allocation.generation])
        .collect();
    // Shows where a failed run stopped. The checker does not read it.
    console(&format!("move-step {name} done"));
    serde_json::json!({
        "step": name, "outputs": outputs,
        "published": {
            "facts": published.facts_generation, "revision": published.bindings_revision,
            "rows": ids},
        "bars": shown, "work_areas": areas, "allocations": allocated, "clicks": clicks})
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let mut bars = Bars {
        desktop: Desktop::start(asked, leaf, client),
        shown: Default::default(),
        requests: Default::default(),
    };
    while bars.desktop.welcome.is_none() {
        bars.desktop.poll();
    }
    bars.until("bar on both outputs", Bars::whole);
    bars.quiet();
    let (pid, members) = bars.desktop.client();

    let mut old = None;
    let mut steps = Vec::new();
    for (name, heads, bounds) in arrangements(asked) {
        if name != "start" {
            bars.rearrange(heads, bounds);
            bars.until("both bars after a change", Bars::whole);
            bars.quiet();
        }
        let mut clicks = Vec::new();
        if name == "back" {
            let old = old.unwrap();
            clicks.push(clicked(&mut bars, |bars| {
                assert_eq!(bars.press_at(old), 0);
                old
            }));
        }
        for output in [LEFT, RIGHT] {
            clicks.push(clicked(&mut bars, |bars| bars.repaint(output)));
        }
        old = clicks.last().map(point);
        steps.push(step(&mut bars, name, clicks));
    }

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "scenario": asked.scenario, "client": name, "launches": bars.desktop.launches,
            "processes": members.len(), "revision": revision,
            "capabilities": format!("{capabilities:#x}"), "steps": steps})
    ));
    bars.desktop.finish();
}

/// A made-up bar on output 2, through the same places and Session's own router.
#[test]
fn a_bar_is_clicked_only_where_its_output_is_now() {
    for second in [at(64, 0), at(0, 64)] {
        let mut heads = [LEFT, RIGHT].map(head);
        let mut bounds = vec![(LEFT, at(0, 0)), (RIGHT, second)];
        for (head, (_, place)) in heads.iter_mut().zip(&mut bounds) {
            (head.size.height, place.height) = (64, 64);
        }
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(&heads)
            .unwrap()
            .with_viewports(&bounds);
        h.backend.keep_pictures();
        h.wm = Some(wm_on_both(RIGHT).1);
        let (key, mut peer) = pull_bar(&mut h);
        h.service_at(&heads, &bounds, ComponentPresentation::Active);
        facts(&mut h, key, &mut peer);
        allocate(&mut h, key, &mut peer, &heads, &bounds, (1, RIGHT));
        // As Session does for a bound output, so the bar keeps its input.
        h.backend
            .runtime_mut()
            .register_output_bar(key.grant, content_id(RIGHT), heads[1])
            .unwrap();
        show(&mut h, key, &mut peer, &heads, RIGHT);
        let asked = Request {
            scenario: "move".into(),
            profile: "base".into(),
            heads: heads.into(),
            bounds,
        };
        let mut points = Vec::new();
        for (name, heads, bounds) in arrangements(&asked) {
            if name != "start" {
                h.backend.replace_outputs(&heads, &bounds).unwrap();
                for (output, _) in &bounds {
                    h.backend.simulate_submit(*output);
                    h.backend.simulate_completion(*output);
                }
            }
            points.push(target(&h.backend, RIGHT, None));
            if name != "back" {
                continue;
            }
            let silent = |h: &mut Harness, peer: &mut ShellConnection| {
                h.owner
                    .with_service(key, |_, t| {
                        t.service_owner_turn().unwrap();
                        t.poll_io().unwrap();
                    })
                    .unwrap();
                peer.poll_content().unwrap().is_none()
            };
            assert_eq!(route_click(&mut h, &heads, &bounds, points[2]), 0);
            assert!((0..20).all(|_| silent(&mut h, &mut peer)), "old place");
            route_click(&mut h, &heads, &bounds, points[3]);
            let record = h.owner.with_service(key, |_, t| wire::read(t, &mut peer).1);
            let ShellContentRecord::Action(action) = record.unwrap() else {
                panic!("an action")
            };
            assert_eq!(action.output, content_id(RIGHT));
        }
        let (x, y) = points[0];
        assert_eq!(points, [(x, y), (x + BY, y + BY), (x + BY, y + BY), (x, y)]);
    }
}
