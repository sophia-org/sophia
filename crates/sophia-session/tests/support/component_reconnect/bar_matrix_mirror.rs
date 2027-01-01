//! Revision 22 with a mirror: output 1 has two heads, and output 2 has one. The
//! client has one bar for the group and one for the other. Supplied besides the
//! flips and the clicks: the group itself, whose heads have the same size.
use super::change::Steps;
use super::*;

/// The heads of each output, in Session's order.
const HEADS: [usize; 2] = [2, 1];

fn grouped(heads: &[HeadlessOutput], bounds: &[(OutputId, Rect)]) -> SessionContentFixture {
    let outputs: Vec<_> = heads.iter().copied().zip(HEADS).collect();
    let mut backend = SessionContentFixture::with_heads(&outputs)
        .unwrap()
        .with_viewports(bounds);
    backend.keep_pictures();
    backend
}

/// What each head of an output shows: where its bar is, and as a whole.
fn heads(backend: &SessionContentFixture, output: OutputId) -> Vec<serde_json::Value> {
    let heads = backend.shown_heads(output);
    heads
        .iter()
        .map(|(head, frame)| {
            let frame = frame.expect("a head that shows nothing");
            let rows = |count: i32| {
                let row = |line: i32| {
                    let start = line as usize * frame.stride as usize;
                    &frame.bytes[start..start + frame.size.width as usize * 4]
                };
                digest(&(0..count).flat_map(row).copied().collect::<Vec<_>>())
            };
            serde_json::json!({
                "head": head.raw(), "bar": rows(i32::from(THICKNESS)),
                "whole": rows(frame.size.height)})
        })
        .collect()
}

/// A click on the group's bar, whose repaint reaches one head before the other.
fn head_by_head(bars: &mut Bars) -> Vec<Vec<serde_json::Value>> {
    let picture = |bars: &Bars| {
        let pictures = bars.desktop.h.backend.bar_pictures(LEFT);
        digest(pictures[0].1.cpu_bytes().unwrap())
    };
    let before = picture(bars);
    assert_eq!(bars.press(LEFT, 1).1, 0);
    bars.desktop.end = Instant::now() + LIMIT;
    loop {
        let desktop = &mut bars.desktop;
        desktop.poll();
        content_pass(&mut desktop.h, desktop.key, &desktop.heads, &desktop.bounds);
        if picture(bars) != before {
            break;
        }
    }
    let backend = &mut bars.desktop.h.backend;
    backend.simulate_submit(LEFT);
    (0..HEADS[0])
        .map(|head| {
            backend.simulate_head_completion(LEFT, head);
            heads(backend, LEFT)
        })
        .collect()
}

pub(super) fn measure(asked: &Request, leaf: usize, name: &str, client: &str) {
    SAID.lock().unwrap().clear();
    let mut bars = Bars {
        desktop: Desktop::start(asked, leaf, client),
        shown: Default::default(),
        requests: Default::default(),
    };
    // Nothing was drawn yet, so the outputs can still get their heads.
    bars.desktop.h.backend = grouped(&asked.heads, &asked.bounds);
    while bars.desktop.welcome.is_none() {
        bars.desktop.poll();
    }
    let mut steps = Steps {
        done: Vec::new(),
        taken: [0; 2],
    };
    let mut shown = Vec::new();
    let mut end = |bars: &mut Bars, name: &str| {
        steps.end(bars, name);
        let backend = &bars.desktop.h.backend;
        shown.push([LEFT, RIGHT].map(|output| heads(backend, output)));
    };
    bars.until("bar on both outputs", Bars::whole);
    end(&mut bars, "ready");
    let (pid, members) = bars.desktop.client();
    let before = bars.allocations();

    let flips = head_by_head(&mut bars);
    end(&mut bars, "group");
    bars.repaint(RIGHT);
    end(&mut bars, "single");

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid.clone(), members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "steps": steps.done,
            "allocations": {"before": before, "after": bars.allocations()},
            "mirror": {"sources": mapped_pictures(&pid), "heads": shown, "flips": flips}})
    ));
    bars.desktop.finish();
}

/// A made-up bar on the group. The primary head's flip presents it, with its input
/// (engine-architecture.md). The other head's own flip follows and adds no outcome.
#[test]
fn the_primary_head_presents_the_bar_before_the_other_shows_it() {
    let outputs = [LEFT, RIGHT].map(head);
    let bounds = [(LEFT, at(0, 0)), (RIGHT, at(64, 0))];
    let mut h = Harness::new();
    h.backend = grouped(&outputs, &bounds);
    h.wm = Some(wm_on_both(LEFT).1);
    let (key, mut peer) = pull_bar(&mut h);
    h.service_at(&outputs, &bounds, ComponentPresentation::Active);
    facts(&mut h, key, &mut peer);
    allocate(&mut h, key, &mut peer, &outputs, &bounds, (1, LEFT));
    let _pixels = wire::upload_sealed(
        &mut wire::Component(&mut h.owner, key),
        &mut peer,
        content_id(LEFT),
        RESOURCE,
        1,
        (1, 1),
        &[1, 2, 3, 255],
    );
    h.owner
        .with_service(key, |_, t| {
            wire::pending_candidate_on(t, &mut peer, 1, content_id(LEFT), 1, RESOURCE);
        })
        .unwrap();
    content_pass(&mut h, key, &outputs, &bounds);
    h.backend.simulate_submit(LEFT);
    // The kinds of outcome and then of action that the client hears of.
    let mut heard = [Vec::new(), Vec::new()];
    let mut wait = |h: &mut Harness| {
        let until = Instant::now() + QUIET;
        while Instant::now() < until {
            h.owner
                .with_service(key, |_, t| {
                    t.service_owner_turn().unwrap();
                    t.poll_io().unwrap();
                })
                .unwrap();
            match peer.poll_content().unwrap() {
                Some((_, ShellContentRecord::CandidateOutcome(outcome))) => {
                    heard[0].push(outcome.kind);
                }
                Some((_, ShellContentRecord::Action(action))) => heard[1].push(action.kind),
                Some(other) => panic!("{other:?}"),
                None => {}
            }
        }
        heard.clone()
    };
    let mut flip = |head| {
        h.backend.simulate_head_completion(LEFT, head);
        let corners = h.backend.shown_heads(LEFT).into_iter();
        let lit = corners.map(|(_, frame)| frame.is_some_and(|f| f.bytes[..3] == [1, 2, 3]));
        let lit: Vec<_> = lit.collect();
        content_pass(&mut h, key, &outputs, &bounds);
        // The bar's one pixel.
        route_click(&mut h, &outputs, &bounds, (0, 0));
        let [outcomes, actions] = wait(&mut h);
        (lit, outcomes, actions)
    };
    // Prepared and Presented, then one Activate for each click.
    assert_eq!(flip(0), (vec![true, false], vec![1, 2], vec![1]));
    assert_eq!(flip(1), (vec![true, true], vec![1, 2], vec![1, 1]));
}

/// Two frames on each output. One flip of the group is not the group.
#[test]
fn a_group_and_a_single_head_are_covered_and_return() {
    let outputs = [LEFT, RIGHT].map(head);
    let mut backend = grouped(&outputs, &[(LEFT, at(0, 0)), (RIGHT, at(64, 0))]);
    let red = sophia_engine::CompositorRgb8 {
        red: 255,
        green: 0,
        blue: 0,
    };
    for epoch in [1, 2] {
        let epoch = sophia_engine::SessionLockEpoch::from_raw(epoch).unwrap();
        let cover = sophia_engine::SessionLockCover::fill(epoch, red);
        backend.queue_lock(Some(cover));
        backend.simulate_submit(RIGHT);
        backend.simulate_completion(RIGHT);
        backend.simulate_submit(LEFT);
        backend.simulate_head_completion(LEFT, 0);
        assert!(backend.lock_coverage().is_none());
        backend.simulate_head_completion(LEFT, 1);
        let proof = backend.lock_coverage().unwrap();
        assert_eq!((proof.epoch, proof.outputs, proof.heads), (epoch, 2, 3));
        let ids = [LEFT, RIGHT].map(|output| {
            let heads = backend.shown_heads(output);
            let lit = |frame: &[u8]| {
                frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| p[..3] == [0, 0, 255])
            };
            assert!(heads.iter().all(|(_, frame)| lit(&frame.unwrap().bytes)));
            heads.iter().map(|(id, _)| id.raw()).collect::<Vec<_>>()
        });
        assert_eq!(ids, [vec![1, 2], vec![3]]);
        backend.queue_lock(None);
        for output in [LEFT, RIGHT] {
            backend.simulate_submit(output);
            backend.simulate_completion(output);
        }
        assert!(backend.lock_coverage().is_none());
    }
    assert!(backend.replace_outputs(&outputs, &[]).is_err());
    backend.teardown();
    assert_eq!(backend.copied_backings(), 0);
}
