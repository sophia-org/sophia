//! Revision 22 when Session cancels a waiting picture of bar 2, as it does when
//! it is short of memory. The bar offers the picture again by itself, and bar 1
//! goes on meanwhile. Supplied: the cancellation, the hold, the flips, the clicks.
use super::change::Steps;
use super::*;

/// The checker requires that this is the source of output 2.
const SOURCE: u16 = 2;
const SLOT: usize = SOURCE as usize - 1;

/// What each source has done so far, in the order of the sources.
struct Counts {
    cancelled: [u64; 2],
    requests: [usize; 2],
    settled: [u64; 2],
    shown: [usize; 2],
    waiting: [bool; 2],
}

impl Counts {
    fn now(bars: &mut Bars) -> Self {
        let probe = bars.probe().unwrap();
        Self {
            cancelled: probe.cancelled,
            requests: bars.requests.each_ref().map(Vec::len),
            settled: probe.settled,
            shown: bars.shown.each_ref().map(Vec::len),
            waiting: [0, 1].map(|n| probe.held[n] && probe.issued[n].is_some()),
        }
    }

    fn since(&self, first: &Self) -> serde_json::Value {
        let more = |now: [u64; 2], first: [u64; 2]| [now[0] - first[0], now[1] - first[1]];
        let seen = |now: [usize; 2], first: [usize; 2]| [now[0] - first[0], now[1] - first[1]];
        serde_json::json!({
            "cancelled": more(self.cancelled, first.cancelled),
            "requests": seen(self.requests, first.requests),
            "settled": more(self.settled, first.settled),
            "shown": seen(self.shown, first.shown), "waiting": self.waiting})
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
    let first = Counts::now(&mut bars);
    let mut counts = Vec::new();

    // One click. Its first offer is cancelled before Session asks for the copy.
    // The copy for the second offer is held.
    bars.transport().cancel_next_waiting_output(SOURCE).unwrap();
    bars.hold(SOURCE, true);
    bars.press(RIGHT, 1);
    bars.until("second offer for output 2", |bars| {
        bars.requests[SLOT].len() > first.requests[SLOT]
    });
    let held = Instant::now();
    steps.end(&mut bars, "cancelled");
    counts.push(Counts::now(&mut bars).since(&first));

    bars.repaint(LEFT);
    steps.end(&mut bars, "other");
    counts.push(Counts::now(&mut bars).since(&first));

    bars.hold(SOURCE, false);
    assert!(held.elapsed() < HELD, "held for {:?}", held.elapsed());
    bars.until("picture after the held copy", |bars| {
        bars.shown[index(RIGHT)].len() > first.shown[index(RIGHT)]
    });
    steps.end(&mut bars, "released");
    counts.push(Counts::now(&mut bars).since(&first));
    let after = bars.allocations();

    let (revision, capabilities) = bars.desktop.welcome.unwrap();
    assert_eq!(bars.desktop.client(), (pid, members.clone()));
    console(&format!(
        "bar-matrix {}",
        serde_json::json!({
            "client": name, "launches": bars.desktop.launches, "processes": members.len(),
            "revision": revision, "capabilities": format!("{capabilities:#x}"),
            "steps": steps.done, "allocations": {"before": before, "after": after},
            "pressure": {"output": RIGHT.raw(), "source": SOURCE, "counts": counts}})
    ));
    bars.desktop.finish();
}
