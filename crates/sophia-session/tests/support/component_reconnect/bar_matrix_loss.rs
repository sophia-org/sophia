//! An older bar, which is told of one output for its whole life. Its neighbour
//! comes, changes its mode and goes, and the bar must not notice. Then its own
//! output goes, which ends it, and Session's next launch chooses again.
//! Supplied besides the flips and the clicks: the new outputs, and the primary
//! that is committed once output 1 is gone.
use super::*;

/// Long enough for Session to act on a change.
const SETTLE: Duration = Duration::from_millis(100);

/// What Session said it told the clients of the outputs.
fn published() -> Vec<String> {
    let said = SAID.lock().unwrap();
    let lines = said.iter();
    lines
        .filter_map(|line| line.strip_prefix("sophia_live_shell_content schema=1 status=outputs "))
        .map(Into::into)
        .collect()
}

/// Every output before, with, and after the change of output 2, then without
/// output 1. Output 2 is resized to half its width and height.
type Layout = (Vec<HeadlessOutput>, Vec<(OutputId, Rect)>);

fn layouts(asked: &Request) -> ([(&'static str, Layout); 5], Layout) {
    let both = (asked.heads.clone(), asked.bounds.clone());
    let one = (both.0[..1].to_vec(), both.1[..1].to_vec());
    let mut resized = both.clone();
    resized.0[1].size.width /= 2;
    resized.0[1].size.height /= 2;
    resized.1[1].1.width /= 2;
    resized.1[1].1.height /= 2;
    let other = both.0[1..].to_vec();
    let bounds = crate::live_session::wm_output_bounds(&other);
    let steps = [
        ("alone", one.clone()),
        ("added", both.clone()),
        ("resized", resized),
        ("removed", one),
        ("returned", both),
    ];
    (steps, (other, bounds))
}

fn flip(h: &mut Harness, heads: &[HeadlessOutput]) {
    for head in heads {
        if h.backend.queued(head.id) {
            h.backend.simulate_submit(head.id);
            h.backend.simulate_completion(head.id);
        }
    }
}

/// What `output` shows of its bar since the last change, and where to click it.
fn look(
    h: &mut Harness,
    (heads, bounds): (&[HeadlessOutput], &[(OutputId, Rect)]),
    key: ComponentConnectionKey,
    name: &str,
    output: OutputId,
) -> (serde_json::Value, (i32, i32)) {
    assert_eq!(
        h.owner.phase(key).ok(),
        Some(ComponentConnectionPhase::Connected),
        "the bar ended in step {name}"
    );
    let rows = h
        .owner
        .with_service(key, |_, wire| wire.content_allocation_snapshots().to_vec())
        .unwrap();
    let [bar] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(bar.output, content_id(output));
    let pictures = h.backend.bar_pictures(output);
    let [(_, picture)] = pictures.as_slice() else {
        panic!("one picture expected in step {name}")
    };
    let image = picture.description();
    let (_, place) = bounds.iter().find(|(id, _)| *id == output).unwrap();
    let rect = Rect {
        height: image.height_px as i32,
        ..*place
    };
    // None until a flip that came after the change.
    let shown = shown_at(&h.backend, bounds, output, rect).unwrap();
    let outputs: Vec<_> = heads
        .iter()
        .zip(bounds)
        .map(|(head, (_, at))| {
            serde_json::json!({
                "id": head.id.raw(), "x": at.x, "y": at.y, "width": at.width,
                "height": at.height, "scale": head.scale})
        })
        .collect();
    let at = target(&h.backend, output, None);
    let step = serde_json::json!({
        "step": name, "outputs": outputs,
        "bar": {
            "output": output.raw(), "allocation": [bar.allocation.id, bar.allocation.generation],
            "width": image.width_px, "height": image.height_px,
            "picture": digest(picture.cpu_bytes().unwrap()), "presented": digest(&shown)},
        "work_areas": work_areas(h, bounds), "click": [at.0, at.1]});
    (step, at)
}

/// What is left of a bar after Session has seen that its output is gone.
fn ended(
    h: &Harness,
    bounds: &[(OutputId, Rect)],
    first: ComponentConnectionKey,
) -> serde_json::Value {
    serde_json::json!({
        "revoked": h.owner.phase(first).unwrap() == ComponentConnectionPhase::Revoked,
        "retry": h.owner.retry_at[first.slot].is_some(),
        "shown": h.backend.shown(RIGHT).is_some(),
        "pictures": h.backend.bar_pictures(RIGHT).len(),
        "work_areas": work_areas(h, bounds)})
}

impl Desktop {
    /// Session passes with a flip of what they queued, a look, and one click.
    /// The client prints its own answer.
    fn step(&mut self, name: &str, output: OutputId) -> serde_json::Value {
        self.end = Instant::now() + LIMIT;
        let until = Instant::now() + SETTLE;
        while Instant::now() < until {
            self.service();
            flip(&mut self.h, &self.heads);
        }
        let outputs = (self.heads.as_slice(), self.bounds.as_slice());
        let (step, at) = look(&mut self.h, outputs, self.key, name, output);
        self.click(at);
        // The checker reads the client's answers between these lines.
        console(&format!("loss-step {name} done"));
        step
    }

    /// Session's last pass over the old outputs, and its rebuild.
    fn change(&mut self, (heads, bounds): Layout) {
        self.service();
        self.rearrange(heads, bounds);
    }

    fn launched(&mut self) {
        while self.welcome.is_none() {
            self.poll();
        }
        drop(self.first_picture());
        // Session registers the shown picture in the pass after it.
        self.service();
        while self.h.owner.work_area_bands().is_empty() {
            self.service();
        }
    }
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let (mut rest, other) = layouts(asked);
    let [(alone, (heads, bounds)), rest @ ..] = &mut rest;
    let launch = Request {
        heads: std::mem::take(heads),
        bounds: std::mem::take(bounds),
        ..asked.clone()
    };
    let mut desktop = Desktop::start(&launch, leaf, client);
    desktop.launched();
    let process = desktop.client();
    let mut steps = vec![desktop.step(alone, LEFT)];
    for (name, outputs) in rest {
        desktop.change(std::mem::take(outputs));
        steps.push(desktop.step(name, LEFT));
    }
    assert_eq!(desktop.client(), process, "another process serves the bar");
    let (revision, capabilities) = desktop.welcome.take().unwrap();
    let launches = desktop.launches;
    let told = published();

    // Output 1 goes, and the desktop has another primary.
    let first = desktop.key;
    desktop.change(other);
    set_primary(desktop.h.wm.as_mut().unwrap(), RIGHT);
    desktop.service();
    flip(&mut desktop.h, &desktop.heads);
    let ended = ended(&desktop.h, &desktop.bounds, first);
    // Session reaps it, waits and starts the next one by itself.
    desktop.end = Instant::now() + LIMIT;
    desktop.key = loop {
        desktop.service();
        match desktop.h.owner.processes.attempt(first.slot) {
            Some(key) if key != first => break key,
            _ => {}
        }
    };
    assert!(desktop.members().is_empty(), "the first process remains");
    (desktop.leaf, desktop.launches) = (leaf + 1, 0);
    desktop.launched();
    let (_, members) = desktop.client();
    let again = desktop.step("again", RIGHT);
    let next = serde_json::json!({
        "launches": desktop.launches, "processes": members.len(),
        "welcome_kept": desktop.welcome == Some((revision, capabilities)),
        "told": published()[told.len()..], "step": again});
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": launches, "processes": process.1.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "told": told, "steps": steps, "ended": ended, "next": next})
    ));
    desktop.finish();
}

/// The same steps with a made-up client, up to the next launch, which needs a
/// process.
#[test]
fn a_one_row_bar_is_looked_at_and_clicked_after_every_change() {
    for second in [at(64, 0), at(0, 64)] {
        let mut heads = [LEFT, RIGHT].map(head);
        heads[1].size = Size {
            width: 128,
            height: 96,
        };
        let asked = Request {
            scenario: "loss".into(),
            profile: "legacy".into(),
            heads: heads.into(),
            bounds: vec![
                (LEFT, at(0, 0)),
                (
                    RIGHT,
                    Rect {
                        width: 128,
                        height: 96,
                        ..second
                    },
                ),
            ],
        };
        let (steps, (other, apart)) = layouts(&asked);
        let (heads, bounds) = &steps[0].1;
        let mut h = Harness::new();
        h.backend = SessionContentFixture::new(heads)
            .unwrap()
            .with_viewports(bounds);
        h.backend.keep_pictures();
        h.wm = Some(wm_on_both(LEFT).1);
        let (key, mut peer) = pull_bar(&mut h);
        h.service_at(heads, bounds, ComponentPresentation::Active);
        facts(&mut h, key, &mut peer);
        allocate(&mut h, key, &mut peer, heads, bounds, (1, LEFT));
        show(&mut h, key, &mut peer, heads, LEFT);
        let mut bars = Vec::new();
        for (n, (name, (heads, bounds))) in steps.iter().enumerate() {
            if n > 0 {
                let (heads, bounds) = &steps[n - 1].1;
                h.service_at(heads, bounds, ComponentPresentation::Active);
                rebuild(&mut h, &steps[n].1.0, &steps[n].1.1);
            }
            for _ in 0..2 {
                h.service_at(heads, bounds, ComponentPresentation::Active);
                flip(&mut h, heads);
            }
            let (step, place) = look(&mut h, (heads, bounds), key, name, LEFT);
            assert_eq!(step["outputs"].as_array().unwrap().len(), heads.len());
            bars.push(step["bar"].clone());
            route_click(&mut h, heads, bounds, place);
            // The next record, so the change told the client nothing.
            let record = h.owner.with_service(key, |_, t| wire::read(t, &mut peer).1);
            let ShellContentRecord::Action(action) = record.unwrap() else {
                panic!("{name}: the click was not the next record")
            };
            let ack = ShellContentRecord::ActionAck(wire::consumed(&action));
            h.owner
                .with_service(key, |_, t| wire::send(t, &mut peer, ack))
                .unwrap();
        }
        assert!(bars.iter().all(|bar| *bar == bars[0]));
        let (_, (heads, bounds)) = &steps[4];
        h.service_at(heads, bounds, ComponentPresentation::Active);
        rebuild(&mut h, &other, &apart);
        set_primary(h.wm.as_mut().unwrap(), RIGHT);
        h.service_at(&other, &apart, ComponentPresentation::Active);
        flip(&mut h, &other);
        assert_eq!(
            ended(&h, &apart, key),
            serde_json::json!({
                "revoked": true, "retry": true, "shown": true, "pictures": 0,
                "work_areas": [[0, 0, 128, 96]]})
        );
    }
}
