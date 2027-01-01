//! One bar for two mirrored heads and one for the other output.
use super::{Bar, Output, Step, lock::Allocations};
use serde::Deserialize;

const SOURCE_BYTES: u64 = 4 << 20;

#[derive(Deserialize)]
pub(super) struct Mirror {
    steps: [Step; 3],
    allocations: Allocations,
    mirror: Group,
}

#[derive(Deserialize)]
struct Group {
    sources: Vec<u64>,
    /// After each step, the heads of output 1 and then of output 2.
    heads: [(Pair, [Head; 1]); 3],
    /// Output 1 after each of its two flips.
    flips: [Pair; 2],
}

type Pair = [Head; 2];

#[derive(Deserialize)]
struct Head {
    head: u64,
    bar: String,
    whole: String,
}

impl Mirror {
    pub(super) fn grouped(&self, outputs: &[Output; 2], layout: &str) -> bool {
        let names = [("ready", [0, 0]), ("group", [1, 0]), ("single", [0, 1])];
        let steps = self.steps.iter().zip(names).zip(&self.mirror.heads).all(
            |((step, (name, actions)), (pair, [other]))| {
                step.step == name
                    && step.actions == actions
                    && step.allocation == self.allocations.before[0]
                    && step.matches(outputs, layout, Some(2), None)
                    && [pair[0].head, pair[1].head, other.head] == [1, 2, 3]
                    && pair.iter().all(|head| head.bar == step.bars[0].picture)
                    && pair[0].whole == pair[1].whole
                    && Bar::is_digest(&pair[0].whole)
                    && Bar::is_digest(&other.whole)
                    && other.bar == step.bars[1].picture
            },
        );
        let [ready, group, single] = &self.mirror.heads;
        let same = |a: &Head, b: &Head| (a.head, &a.bar, &a.whole) == (b.head, &b.bar, &b.whole);
        let [one, both] = &self.mirror.flips;
        steps
            && self.allocations.kept()
            && self.mirror.sources == [SOURCE_BYTES; 2]
            && ready.0[0].bar != ready.1[0].bar
            && ready.0[0].bar != group.0[0].bar
            && ready.0[0].whole != group.0[0].whole
            && same(&ready.1[0], &group.1[0])
            && group.0.iter().zip(&single.0).all(|(a, b)| same(a, b))
            && group.1[0].bar != single.1[0].bar
            && group.1[0].whole != single.1[0].whole
            && same(&one[0], &group.0[0])
            && same(&one[1], &ready.0[1])
            && both.iter().zip(&group.0).all(|(a, b)| same(a, b))
    }
}
