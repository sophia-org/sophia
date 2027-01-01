//! One cancelled offer for bar 2, one retry that the client makes by itself,
//! and bar 1 repainted while the copy for that retry is held.
use super::{Output, Step, lock::Allocations};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Pressure {
    steps: [Step; 4],
    allocations: Allocations,
    pressure: Cancelled,
}

#[derive(Deserialize)]
struct Cancelled {
    output: u32,
    source: u16,
    counts: [Counts; 3],
}

/// Since both bars were ready, for each source.
#[derive(Deserialize, Eq, PartialEq)]
struct Counts {
    cancelled: [u32; 2],
    requests: [u32; 2],
    settled: [u32; 2],
    shown: [u32; 2],
    waiting: [bool; 2],
}

impl Pressure {
    pub(super) fn retried(&self, outputs: &[Output; 2], layout: &str) -> bool {
        // The cancelled offer settles without a request. Only its retry has one.
        let counts = [
            ([0, 1], [0, 1], [0, 0], true),
            ([1, 1], [1, 1], [1, 0], true),
            ([1, 1], [1, 2], [1, 1], false),
        ]
        .map(|(requests, settled, shown, held)| Counts {
            cancelled: [0, 1],
            requests,
            settled,
            shown,
            waiting: [false, held],
        });
        let steps = [
            ("ready", [0, 0]),
            ("cancelled", [0, 1]),
            ("other", [1, 0]),
            ("released", [0, 0]),
        ];
        let [ready, cancelled, other, released] = self
            .steps
            .each_ref()
            .map(|step| step.bars.iter().map(|bar| &bar.picture).collect::<Vec<_>>());
        self.allocations.kept()
            && (self.pressure.output, self.pressure.source) == (2, 2)
            && self.pressure.counts == counts
            && self.steps.iter().zip(steps).all(|(step, (name, actions))| {
                step.step == name
                    && step.actions == actions
                    && step.allocation == self.allocations.before[0]
                    && step.matches(outputs, layout, Some(2), None)
            })
            // `matches` has found two bars in every step.
            && ready == cancelled
            && other[0] != ready[0]
            && other[1] == ready[1]
            && released[0] == other[0]
            && released[1] != ready[1]
    }
}
