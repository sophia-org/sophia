//! Revision 22 under a lock: two bars that are ready and idle are covered and
//! return. The lock state, the cover, the revocation and the proof of coverage
//! are Session's own. Supplied: the flips, the clicks, and the accepted verdict.
use super::change::Steps;
use super::*;
use crate::session_lock::{SessionLockStart, SessionUnlockVerdict, SessionVerdictOutcome};
use sophia_engine::{CompositorRgb8, PresentedContentTarget, SessionLockCover};

/// Session's own start of a lock, as far as it concerns a bar.
fn begin(h: &mut Harness) {
    let Ok(SessionLockStart::Started(epoch)) = h.lock.lock() else {
        panic!("no new lock")
    };
    h.owner.revoke_pending_actions().unwrap();
    let black = CompositorRgb8 {
        red: 0,
        green: 0,
        blue: 0,
    };
    h.backend
        .queue_lock(Some(SessionLockCover::fill(epoch, black)));
}

/// True once, when every output shows the cover.
fn covered(h: &mut Harness) -> bool {
    let proof = h.backend.lock_coverage();
    h.lock.observe_covered(proof.map(|proof| proof.epoch), true)
}

/// The cover goes before the lock lets go of the input.
fn end(h: &mut Harness) {
    let attempt = h.lock.begin_attempt().unwrap();
    let outcome = h.lock.settle(attempt, SessionUnlockVerdict::Accepted);
    assert!(matches!(outcome, SessionVerdictOutcome::Unlocking(_)));
    h.backend.queue_lock(None);
    assert!(h.lock.observe_unlocked(true));
}

/// Target 1 of a bar, as presented.
pub(super) fn presented(h: &Harness, output: OutputId) -> PresentedContentTarget {
    let scenes = h.backend.runtime().input_projections();
    let scene = scenes.iter().find(|scene| scene.output == output).unwrap();
    let targets = &scene.content[0].targets;
    let target = targets.iter().find(|target| target.target_id == 1);
    target.unwrap().clone()
}

/// How many activations Session issues for targets of an earlier picture.
pub(super) fn replayed(h: &mut Harness, old: &[PresentedContentTarget]) -> usize {
    old.iter()
        .filter_map(|target| {
            component_service::issue_component_activation(
                &mut h.owner,
                target.clone(),
                h.backend.runtime(),
                &mut h.catalog,
            )
            .unwrap()
        })
        .count()
}

impl Bars {
    pub(super) fn allocations(&mut self) -> Vec<[u64; 2]> {
        let mut rows = self.desktop.allocated();
        rows.sort_by_key(|row| row.output.id);
        rows.iter()
            .map(|row| [row.allocation.id, row.allocation.generation])
            .collect()
    }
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
    let mut steps = Steps {
        done: Vec::new(),
        taken: [0; 2],
    };
    bars.until("bar on both outputs", Bars::whole);
    steps.end(&mut bars, "ready");
    let (pid, members) = bars.desktop.client();
    let before = bars.allocations();
    let old = [LEFT, RIGHT].map(|output| presented(&bars.desktop.h, output));
    let at = [LEFT, RIGHT].map(|output| target(&bars.desktop.h.backend, output, Some(1)));

    begin(&mut bars.desktop.h);
    // The bars are still on the outputs, whose flips are to come.
    let covering = replayed(&mut bars.desktop.h, &old);
    bars.until("cover on both outputs", |bars| covered(&mut bars.desktop.h));
    let dismissed: usize = at.iter().map(|at| bars.press_at(*at)).sum();
    let under = replayed(&mut bars.desktop.h, &old);
    steps.end(&mut bars, "covered");
    let proof = bars.desktop.h.backend.lock_coverage().unwrap();
    let cover = [LEFT, RIGHT].map(|output| digest(&bars.pixels(output, bars.place(output))));

    end(&mut bars.desktop.h);
    bars.until("return of both bars", Bars::whole);
    let returned = replayed(&mut bars.desktop.h, &old);
    steps.end(&mut bars, "returned");
    let after = bars.allocations();

    bars.repaint(LEFT);
    bars.repaint(RIGHT);
    steps.end(&mut bars, "clicked");

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "steps": steps.done, "allocations": {"before": before, "after": after},
            "lock": {
                "epoch": proof.epoch.raw(), "outputs": proof.outputs, "heads": proof.heads,
                "cover": cover, "clicks": at, "dismissed": dismissed,
                "replayed": {"covering": covering, "covered": under, "returned": returned}}})
    ));
    bars.desktop.finish();
}

/// A made-up bar on output 1. One covered output is not a covered session.
#[test]
fn a_lock_is_proven_by_both_outputs_and_replays_nothing() {
    let heads = [LEFT, RIGHT].map(head);
    let bounds = [(LEFT, at(0, 0)), (RIGHT, at(64, 0))];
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
    let before = h.backend.shown(LEFT).unwrap().bytes.clone();
    let old = [presented(&h, LEFT)];
    let flip = |h: &mut Harness, output| {
        h.backend.simulate_submit(output);
        h.backend.simulate_completion(output);
    };

    begin(&mut h);
    assert_eq!(replayed(&mut h, &old), 0);
    flip(&mut h, LEFT);
    assert!(!covered(&mut h), "output 2 is not covered yet");
    flip(&mut h, RIGHT);
    assert!(covered(&mut h));
    let proof = h.backend.lock_coverage().unwrap();
    assert_eq!((proof.outputs, proof.heads), (2, 2));
    assert_ne!(h.backend.shown(LEFT).unwrap().bytes, before);
    assert_eq!(replayed(&mut h, &old), 0);

    end(&mut h);
    flip(&mut h, LEFT);
    flip(&mut h, RIGHT);
    assert!(h.backend.lock_coverage().is_none());
    assert_eq!(h.backend.shown(LEFT).unwrap().bytes, before);
    assert_eq!(replayed(&mut h, &old), 0);
    let fresh = [presented(&h, LEFT)];
    assert_eq!(
        replayed(&mut h, &fresh),
        1,
        "the returned bar takes a click"
    );
}
